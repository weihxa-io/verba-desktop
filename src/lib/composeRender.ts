// compose_document 前端渲染：把自包含 HTML 渲染为 PNG/JPG/PDF（系统 WebView 渲染 + 捕获）。
// 关键：尊重文档自身的 @page 尺寸与自带 .page 分页；否则回退到“整篇克隆 + 平移 + 超高块缩放”。
import { toCanvas } from "html-to-image";
import { jsPDF } from "jspdf";
import { commands } from "../ipc";

const MM2PX = 3.7795275591;
const MM2PT = 2.8346456693;
const MAX_DIM = 15000;
const RENDER_RATIO = 2;

function base64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}
function bytesToBase64(bytes: Uint8Array): string {
  let bin = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode.apply(null, Array.from(bytes.subarray(i, i + chunk)));
  }
  return btoa(bin);
}
function dataUrlToBytes(url: string): Uint8Array {
  return base64ToBytes(url.split(",")[1] ?? "");
}

/** 解析 @page size → 页面尺寸（mm）+ 是否声明了 @page。默认 A4 竖版。 */
function parsePageSize(css: string): { pwMm: number; phMm: number; hasPage: boolean } {
  const named: Record<string, [number, number]> = {
    a3: [297, 420],
    a4: [210, 297],
    a5: [148, 210],
    letter: [215.9, 279.4],
    legal: [215.9, 355.6],
    tabloid: [279.4, 431.8],
  };
  let w = 210;
  let h = 297;
  let hasPage = false;
  const blocks = css.match(/@page[^{]*\{[^}]*\}/gi) ?? [];
  for (const b of blocks) {
    const m = /size\s*:\s*([^;}]+)/i.exec(b);
    if (!m) continue;
    hasPage = true;
    const val = m[1].trim().toLowerCase();
    const landscape = val.includes("landscape");
    const portrait = val.includes("portrait");
    let namedSize: [number, number] | null = null;
    for (const key of Object.keys(named)) {
      if (val.includes(key)) {
        namedSize = named[key];
        break;
      }
    }
    if (namedSize) {
      // 命名尺寸：按 portrait/landscape 关键字归一化；裸命名默认竖版
      w = namedSize[0];
      h = namedSize[1];
      if (landscape && w < h) [w, h] = [h, w];
      else if (!landscape && w > h) [w, h] = [h, w];
    } else {
      // 显式宽高（mm/in）：方向已由宽高本身决定，原样采用；仅当写了关键字才交换
      const mm = [...val.matchAll(/([\d.]+)\s*mm/g)].map((x) => parseFloat(x[1]));
      const inch = [...val.matchAll(/([\d.]+)\s*in/g)].map((x) => parseFloat(x[1]) * 25.4);
      const dims = mm.length >= 2 ? mm : inch.length >= 2 ? inch : null;
      if (dims) {
        w = dims[0];
        h = dims[1];
        if (landscape && w < h) [w, h] = [h, w];
        if (portrait && w > h) [w, h] = [h, w];
      }
    }
  }
  return { pwMm: w, phMm: h, hasPage };
}

async function waitImages(root: HTMLElement): Promise<void> {
  const imgs = Array.from(root.querySelectorAll("img"));
  await Promise.all(
    imgs.map(async (img) => {
      if (!img.complete) {
        await new Promise<void>((res) => {
          img.onload = () => res();
          img.onerror = () => res();
        });
      }
      try {
        await (img as any).decode?.();
      } catch {
        /* ignore */
      }
    }),
  );
}

/** 兜底：把「内容图」强制 object-fit:contain，避免被 cover 裁切；全幅背景图（绝对定位铺满）保持原样。 */
function fixImages(root: HTMLElement) {
  // 要求“图不裁切”：所有 <img>（含整页背景图）一律 contain
  for (const img of Array.from(root.querySelectorAll("img"))) {
    const cs = getComputedStyle(img);
    if (cs.objectFit && cs.objectFit !== "fill") {
      img.style.objectFit = "contain";
      img.style.objectPosition = "center";
    }
  }
  for (const el of Array.from(root.querySelectorAll<HTMLElement>("*"))) {
    const cs = getComputedStyle(el);
    if (cs.backgroundImage && cs.backgroundImage.includes("url(") && cs.backgroundSize.includes("cover")) {
      el.style.backgroundSize = "contain";
      el.style.backgroundRepeat = "no-repeat";
      el.style.backgroundPosition = "center";
    }
  }
}

function isBlank(canvas: HTMLCanvasElement): boolean {
  try {
    const c = document.createElement("canvas");
    c.width = 24;
    c.height = 24;
    const ctx = c.getContext("2d")!;
    ctx.drawImage(canvas, 0, 0, 24, 24);
    const d = ctx.getImageData(0, 0, 24, 24).data;
    for (let i = 0; i < d.length; i += 4) {
      if (d[i] < 245 || d[i + 1] < 245 || d[i + 2] < 245) return false;
    }
    return true;
  } catch {
    return false;
  }
}

function blockPath(content: HTMLElement): number[] {
  const path: number[] = [];
  let node: HTMLElement = content;
  for (let d = 0; d < 3; d++) {
    const kids = Array.from(node.children) as HTMLElement[];
    if (kids.length === 1 && (kids[0].children?.length ?? 0) >= 1) {
      path.push(0);
      node = kids[0];
    } else break;
  }
  return path;
}
function nodeAtPath(root: HTMLElement, path: number[]): HTMLElement {
  let n: HTMLElement = root;
  for (const i of path) n = n.children[i] as HTMLElement;
  return n;
}

/** 文档自带的“页”元素（class 含 page/sheet/slide 或 分页符）。 */
function detectPages(container: HTMLElement): HTMLElement[] {
  const kids = Array.from(container.children) as HTMLElement[];
  const isPage = (el: HTMLElement) => {
    const cs = getComputedStyle(el);
    if (cs.breakAfter === "page" || cs.pageBreakAfter === "always") return true;
    return /\b(page|sheet|slide)\b/i.test(el.className || "");
  };
  const pages = kids.filter(isPage);
  // 至少 2 个、且占多数才认为是“已分页文档”
  return pages.length >= 2 && pages.length >= kids.length - 1 ? pages : [];
}

type BlockMeta = { top: number; bottom: number; height: number; width: number; marginTop: number };
type Page = { start: number; scaledIndex: number | null; startIdx: number; endIdx: number };

function measure(content: HTMLElement, container: HTMLElement): BlockMeta[] {
  const base = content.getBoundingClientRect().top;
  return (Array.from(container.children) as HTMLElement[]).map((b) => {
    const r = b.getBoundingClientRect();
    const mt = parseFloat(getComputedStyle(b).marginTop) || 0;
    return { top: r.top - base, bottom: r.bottom - base, height: r.height, width: r.width, marginTop: mt };
  });
}

function paginate(metas: BlockMeta[], pageH: number): Page[] {
  const pages: Page[] = [];
  if (metas.length === 0) return [{ start: 0, scaledIndex: null, startIdx: 0, endIdx: 0 }];
  let startIdx = 0;
  let start = metas[0].top - metas[0].marginTop;
  for (let k = 0; k < metas.length; k++) {
    const m = metas[k];
    if (m.height > pageH) {
      if (k > startIdx) pages.push({ start, scaledIndex: null, startIdx, endIdx: k });
      pages.push({ start: Math.max(0, m.top - m.marginTop), scaledIndex: k, startIdx: k, endIdx: k + 1 });
      startIdx = k + 1;
      if (startIdx < metas.length) start = metas[startIdx].top - metas[startIdx].marginTop;
      continue;
    }
    if (k > startIdx && m.bottom - start > pageH) {
      pages.push({ start, scaledIndex: null, startIdx, endIdx: k });
      startIdx = k;
      start = m.top - m.marginTop;
    }
  }
  if (startIdx < metas.length) pages.push({ start, scaledIndex: null, startIdx, endIdx: metas.length });
  return pages;
}

const TRANSPARENT_PX =
  "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==";

function makeFallbackPageEl(
  content: HTMLElement,
  path: number[],
  pg: Page,
  metas: BlockMeta[],
  pageW: number,
  pageH: number,
): HTMLElement {
  const page = document.createElement("div");
  page.style.cssText = `position:relative;width:${pageW}px;height:${pageH}px;overflow:hidden;background:#ffffff;`;
  const clone = content.cloneNode(true) as HTMLElement;
  clone.style.position = "absolute";
  clone.style.left = "0";
  clone.style.top = `${-pg.start}px`;
  clone.style.width = `${pageW}px`;
  const container = nodeAtPath(clone, path);
  // 逐页只保留本页块内的图片：非本页块的 <img> 替换为透明像素，避免整篇巨图塞进单页 foreignObject 导致空白
  Array.from(container.children).forEach((child, i) => {
    if (i < pg.startIdx || i >= pg.endIdx) {
      child.querySelectorAll("img").forEach((im) => ((im as HTMLImageElement).src = TRANSPARENT_PX));
    }
  });
  if (pg.scaledIndex != null) {
    const blk = container.children[pg.scaledIndex] as HTMLElement;
    const m = metas[pg.scaledIndex];
    const scale = Math.min(pageH / m.height, pageW / Math.max(1, m.width));
    blk.style.transformOrigin = "top left";
    blk.style.transform = `scale(${scale})`;
  }
  page.appendChild(clone);
  return page;
}

async function captureEl(el: HTMLElement, w: number, h: number, ratio: number): Promise<HTMLCanvasElement> {
  return (await toCanvas(el, {
    pixelRatio: ratio,
    backgroundColor: "#ffffff",
    width: w,
    height: h,
    // 字体已由后端内联为 data URI，无需再扫描/注入主文档（更轻、避免重排）
    skipFonts: true,
  } as any)) as HTMLCanvasElement;
}
function adaptiveRatio(h: number): number {
  return h * RENDER_RATIO > MAX_DIM ? Math.max(1, MAX_DIM / h) : RENDER_RATIO;
}

export async function renderCompose(payload: {
  requestId: string;
  html: string;
  format: string;
  targetPath: string;
}) {
  const { requestId, html, format, targetPath } = payload;
  const styleEl = document.createElement("style");
  const host = document.createElement("div");
  // 离屏容器：固定且 0×0 + 裁剪，完全不参与主界面布局/滚动，避免生成时主画面“缩窄”
  host.style.cssText =
    "position:fixed;left:0;top:0;width:0;height:0;overflow:hidden;pointer-events:none;z-index:-1;";
  const content = document.createElement("div");
  content.style.cssText =
    "position:absolute;left:0;top:0;background:#ffffff;color:#000;font-family:-apple-system,'Segoe UI','PingFang SC',sans-serif;";
  try {
    await commands.writeTextFile("/tmp/verba-compose.html", html).catch(() => {});
    const doc = new DOMParser().parseFromString(html, "text/html");
    const css = Array.from(doc.querySelectorAll("style"))
      .map((s) => s.textContent ?? "")
      .join("\n");
    styleEl.textContent = css;
    document.head.appendChild(styleEl);

    const { pwMm, phMm, hasPage } = parsePageSize(css);
    let W = pwMm;
    let H = phMm;
    host.style.width = `${Math.round(W * MM2PX)}px`;
    content.style.width = `${Math.round(W * MM2PX)}px`;
    content.innerHTML = doc.body?.innerHTML ?? html;
    host.appendChild(content);
    document.body.appendChild(host);

    // 无 @page：按内容宽度推断方向（>950px 视作横版）
    if (!hasPage) {
      const probe = content.scrollWidth;
      if (probe > 950) {
        W = 297;
        H = 210;
      }
      host.style.width = `${Math.round(W * MM2PX)}px`;
      content.style.width = `${Math.round(W * MM2PX)}px`;
    }
    let pageW = Math.round(W * MM2PX);
    let pageH = Math.round(H * MM2PX);
    let pwPt = W * MM2PT;
    let phPt = H * MM2PT;

    fixImages(content);
    await waitImages(content);
    try {
      await (document as any).fonts?.ready;
    } catch {
      /* ignore */
    }
    await new Promise((r) => setTimeout(r, 40));
    await new Promise((r) => requestAnimationFrame(() => r(null)));

    // 安全网：内容实际需要的宽度明显超过当前页宽（且当前是竖版）→ 自动改横版，避免被裁
    {
      const needW = content.scrollWidth;
      if (needW > pageW + 8 && pageH > pageW) {
        [W, H] = [H, W];
        host.style.width = `${Math.round(W * MM2PX)}px`;
        content.style.width = `${Math.round(W * MM2PX)}px`;
        pageW = Math.round(W * MM2PX);
        pageH = Math.round(H * MM2PX);
        pwPt = W * MM2PT;
        phPt = H * MM2PT;
        await new Promise((r) => requestAnimationFrame(() => r(null)));
      }
    }

    let bytes: Uint8Array;
    if (format === "pdf") {
      const pdf = new jsPDF({
        unit: "pt",
        format: [pwPt, phPt],
        orientation: pwPt >= phPt ? "landscape" : "portrait",
      });
      const addPageImage = (canvas: HTMLCanvasElement, first: boolean) => {
        if (!first) pdf.addPage();
        pdf.addImage(canvas.toDataURL("image/jpeg", 0.92), "JPEG", 0, 0, pwPt, phPt);
      };
      const path = blockPath(content);
      const container = nodeAtPath(content, path);
      const sections = detectPages(container);
      let first = true;
      let pn = 0;
      await commands
        .writeTextFile(
          "/tmp/verba-compose-debug.txt",
          JSON.stringify(
            {
              cssHasPage: /@page/.test(css),
              size: `${W}x${H}mm -> ${pageW}x${pageH}px`,
              imgCount: content.querySelectorAll("img").length,
              childCount: container.children.length,
              sectionCount: sections.length,
              contentW: content.scrollWidth,
              contentH: content.scrollHeight,
            },
            null,
            2,
          ),
        )
        .catch(() => {});
      if (sections.length) {
        for (const sec of sections) {
          const h = Math.max(pageH, sec.scrollHeight);
          const canvas = await captureEl(sec, pageW, h, adaptiveRatio(h));
          await commands
            .writeBinaryBase64(`/tmp/verba-page-${pn}.png`, canvas.toDataURL("image/png").split(",")[1] ?? "")
            .catch(() => {});
          pn++;
          if (!isBlank(canvas)) {
            addPageImage(canvas, first);
            first = false;
          }
        }
      } else {
        const metas = measure(content, container);
        const pages = paginate(metas, pageH);
        for (const pg of pages) {
          const pageEl = makeFallbackPageEl(content, path, pg, metas, pageW, pageH);
          host.appendChild(pageEl);
          await new Promise((r) => requestAnimationFrame(() => r(null)));
          const canvas = await captureEl(pageEl, pageW, pageH, RENDER_RATIO);
          await commands
            .writeBinaryBase64(`/tmp/verba-page-${pn}.png`, canvas.toDataURL("image/png").split(",")[1] ?? "")
            .catch(() => {});
          pn++;
          pageEl.remove();
          if (!isBlank(canvas)) {
            addPageImage(canvas, first);
            first = false;
          }
        }
      }
      if (first) throw new Error("渲染结果为空（无法栅格化该 HTML）");
      bytes = new Uint8Array(pdf.output("arraybuffer"));
    } else {
      const contentH = content.scrollHeight;
      const canvas = await captureEl(content, pageW, contentH, adaptiveRatio(contentH));
      await commands
        .writeBinaryBase64("/tmp/verba-full.png", canvas.toDataURL("image/png").split(",")[1] ?? "")
        .catch(() => {});
      if (isBlank(canvas)) throw new Error("渲染结果为空（WebView 无法栅格化该 HTML）");
      bytes =
        format === "png"
          ? dataUrlToBytes(canvas.toDataURL("image/png"))
          : dataUrlToBytes(canvas.toDataURL("image/jpeg", 0.92));
    }

    await commands.writeBinaryBase64(targetPath, bytesToBase64(bytes));
    await commands.composeRenderDone(requestId, true, "");
  } catch (e) {
    await commands.composeRenderDone(requestId, false, String(e));
  } finally {
    try {
      document.body.removeChild(host);
    } catch {
      /* ignore */
    }
    try {
      document.head.removeChild(styleEl);
    } catch {
      /* ignore */
    }
  }
}
