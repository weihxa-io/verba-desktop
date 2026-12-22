import { WebviewWindow } from "@tauri-apps/api/webviewWindow";

export type WindowLabel = "settings" | "manager" | "usage" | "about" | "workflow-history" | "workflow-help" | "image-viewer";

const specs: Record<WindowLabel, { title: string; w: number; h: number; minW: number; minH: number }> = {
  settings: { title: "设置", w: 560, h: 700, minW: 420, minH: 420 },
  manager: { title: "管理", w: 880, h: 640, minW: 560, minH: 420 },
  usage: { title: "用量统计", w: 820, h: 640, minW: 520, minH: 420 },
  about: { title: "关于 Verba", w: 380, h: 520, minW: 320, minH: 420 },
  "workflow-history": { title: "运行历史", w: 820, h: 560, minW: 720, minH: 480 },
  "workflow-help": { title: "工作流填写帮助", w: 640, h: 580, minW: 560, minH: 520 },
  "image-viewer": { title: "图片", w: 900, h: 680, minW: 480, minH: 420 },
};

/** 打开（或聚焦）一个独立窗口。 */
export async function openWindow(label: WindowLabel, opts?: { tab?: string; id?: string }) {
  const existing = await WebviewWindow.getByLabel(label);
  if (existing) {
    await existing.show();
    await existing.setFocus();
    return;
  }
  const s = specs[label];
  const params = new URLSearchParams({ window: label });
  if (opts?.tab) params.set("tab", opts.tab);
  if (opts?.id) params.set("id", opts.id);
  const win = new WebviewWindow(label, {
    url: `index.html?${params.toString()}`,
    title: s.title,
    width: s.w,
    height: s.h,
    minWidth: s.minW,
    minHeight: s.minH,
    resizable: true,
  });
  win.once("tauri://error", (e) => console.error("window error", e));
}

/** 打开工作流「填写帮助」窗口（单实例复用）。 */
export async function openWorkflowHelp() {
  const label = "workflow-help";
  const existing = await WebviewWindow.getByLabel(label);
  if (existing) {
    await existing.show();
    await existing.setFocus();
    return;
  }
  const s = specs["workflow-help"];
  const params = new URLSearchParams({ window: "workflow-help" });
  const win = new WebviewWindow(label, {
    url: `index.html?${params.toString()}`,
    title: s.title,
    width: s.w,
    height: s.h,
    minWidth: s.minW,
    minHeight: s.minH,
    resizable: true,
  });
  win.once("tauri://error", (e) => console.error("window error", e));
}

/** 打开某工作流的运行历史窗口（按 graphID 独立窗口，复用已开窗口）。 */
export async function openWorkflowHistory(graphID: string) {
  const label = `workflow-history-${graphID}`;
  const existing = await WebviewWindow.getByLabel(label);
  if (existing) {
    await existing.show();
    await existing.setFocus();
    return;
  }
  const s = specs["workflow-history"];
  const params = new URLSearchParams({ window: "workflow-history", id: graphID });
  const win = new WebviewWindow(label, {
    url: `index.html?${params.toString()}`,
    title: s.title,
    width: s.w,
    height: s.h,
    minWidth: s.minW,
    minHeight: s.minH,
    resizable: true,
  });
  win.once("tauri://error", (e) => console.error("window error", e));
}

/** 打开独立图片查看窗口（单实例；携带图片列表与当前索引）。 */
export async function openImageViewer(images: string[], index: number) {
  const label = "image-viewer";
  const params = new URLSearchParams({
    window: "image-viewer",
    images: JSON.stringify(images),
    index: String(index),
  });
  const existing = await WebviewWindow.getByLabel(label);
  if (existing) {
    const { emit } = await import("@tauri-apps/api/event");
    await emit("image-viewer://load", { images, index });
    await existing.show();
    await existing.setFocus();
    return;
  }
  const s = specs["image-viewer"];
  const win = new WebviewWindow(label, {
    url: `index.html?${params.toString()}`,
    title: s.title,
    width: s.w,
    height: s.h,
    minWidth: s.minW,
    minHeight: s.minH,
    resizable: true,
  });
  win.once("tauri://error", (e) => console.error("window error", e));
}
