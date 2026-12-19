// 工作流运行/选择的共享状态：支持多个并行运行；运行事件脱离组件生命周期。
import { commands } from "../ipc";
import { listen } from "@tauri-apps/api/event";
import { t } from "./i18n.svelte";

export type ActiveRun = {
  graph: any;
  inputs: Record<string, string>;
  nodeStatus: Record<string, string>;
  nodeOutput: Record<string, string>;
  status: string; // running | queued | done | error | cancelled
  name: string;
};

export const wf = $state({
  // 多次运行（各自独立的图快照）
  active: {} as Record<string, ActiveRun>,
  liveRunId: null as string | null,
  // 历史
  runs: [] as any[],
  // 选择/编辑
  selectedGraphId: null as string | null,
  selectedRunId: null as string | null,
  editing: null as any,
  dirty: false,
  view: "graph" as "graph" | "run" | "live",
});

let wired = false;
export async function wireWorkflowEvents() {
  if (wired) return;
  try {
    wf.runs = await commands.graphHistory();
    await listen("run:queued", (e) => {
      const p = e.payload as { runId: string };
      const a = wf.active[p.runId];
      if (a) a.status = "queued";
    });
    await listen("run:status", (e) => {
      const p = e.payload as { runId: string; id: string; status: string };
      const a = wf.active[p.runId];
      if (a) a.nodeStatus[p.id] = p.status;
    });
    await listen("run:output", (e) => {
      const p = e.payload as { runId: string; id: string; text: string };
      const a = wf.active[p.runId];
      if (a) a.nodeOutput[p.id] = p.text;
    });
    await listen("run:end", async (e) => {
      const p = e.payload as { runId?: string; ok?: boolean; status?: string };
      const runId = p?.runId ?? null;
      const a = runId ? wf.active[runId] : null;
      const name = a?.name ?? "";
      const ok = p?.ok ?? p?.status === "done";
      if (a) a.status = p?.status ?? (ok ? "done" : "error");
      // 未被查看的运行结束后从活动表移除（历史里已有记录）
      if (runId && wf.liveRunId !== runId) delete wf.active[runId];
      try {
        wf.runs = await commands.graphHistory();
      } catch {
        /* ignore */
      }
      // 系统通知（若启用）
      try {
        const s = await commands.settingsGet();
        if (s.notificationsEnabled) {
          const n = await import("@tauri-apps/plugin-notification");
          let granted = await n.isPermissionGranted();
          if (!granted) granted = (await n.requestPermission()) === "granted";
          if (granted) n.sendNotification({ title: t("工作流"), body: `${name} ${ok ? t("工作流已完成") : t("工作流失败")}` });
        }
      } catch {
        /* ignore */
      }
    });
    wired = true;
  } catch (err) {
    console.error("wireWorkflowEvents failed", err);
  }
}

export function activeList(): { id: string; run: ActiveRun }[] {
  return Object.entries(wf.active).map(([id, run]) => ({ id, run }));
}
export function runningList(): { id: string; run: ActiveRun }[] {
  return activeList().filter((x) => x.run.status === "running" || x.run.status === "queued");
}
export function isLiveActive(): boolean {
  const a = wf.liveRunId ? wf.active[wf.liveRunId] : null;
  return !!a && (a.status === "running" || a.status === "queued");
}
/** 由某次运行的快照 + 节点状态构造步骤（与画布渲染共用）。 */
export function stepsFor(a: ActiveRun): any[] {
  const g = a.graph;
  if (!g) return [];
  const steps: any[] = [];
  for (const n of g.nodes ?? []) steps.push({ id: n.id, title: n.title, kind: n.type, status: a.nodeStatus[n.id] ?? "pending", depth: 0, output: a.nodeOutput[n.id] });
  for (const [parent, sub] of Object.entries(g.subgraphs ?? {})) {
    for (const b of (sub as any).nodes ?? []) steps.push({ id: b.id, title: b.title, kind: b.type, status: a.nodeStatus[b.id] ?? "pending", depth: 1, parent, output: a.nodeOutput[b.id] });
  }
  return steps;
}
