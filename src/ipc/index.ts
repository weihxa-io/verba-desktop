// IPC 层：再导出 specta 生成的命令/类型，并补充事件与工具。
export * from "./bindings";
export { commands } from "./bindings";

import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { convertFileSrc } from "@tauri-apps/api/core";

export { listen, convertFileSrc };
export type { UnlistenFn };

/** Rust → 前端事件名（见 CONTRACTS.md）。 */
export const Events = {
  delta: "llm://delta",
  reasoning: "llm://reasoning",
  done: "llm://done",
  error: "llm://error",
} as const;
