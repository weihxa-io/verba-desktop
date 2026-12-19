// 图式工作流：节点类型元数据（图标/label/是否需要模型等）。
import { t } from "../lib/i18n.svelte";

export type NodeType =
  | "start" | "llm" | "agent" | "tool" | "knowledge"
  | "transform" | "aggregator" | "ifElse" | "approval" | "end";

export const NODE_TYPES: NodeType[] = [
  "start", "llm", "agent", "tool", "knowledge",
  "transform", "aggregator", "ifElse", "approval", "end",
];

export function nodeLabel(type: NodeType): string {
  switch (type) {
    case "start": return t("开始");
    case "llm": return t("模型");
    case "agent": return t("智能体");
    case "tool": return t("工具");
    case "knowledge": return t("知识库");
    case "transform": return t("转换");
    case "aggregator": return t("聚合");
    case "ifElse": return t("条件");
    case "approval": return t("人工确认");
    case "end": return t("结束");
  }
}

export function nodeIcon(type: NodeType): string {
  switch (type) {
    case "start": return "play";
    case "llm": return "text.bubble";
    case "agent": return "person.crop.circle";
    case "tool": return "wrench.and.screwdriver";
    case "knowledge": return "books.vertical";
    case "transform": return "arrow.up";
    case "aggregator": return "chart.bar";
    case "ifElse": return "point.3";
    case "approval": return "hand.raised";
    case "end": return "circle";
  }
}

export function nodeColor(type: NodeType): string {
  switch (type) {
    case "start": return "#10b981";
    case "end": return "#64748b";
    case "llm": return "#6366f1";
    case "agent": return "#8b5cf6";
    case "tool": return "#0ea5e9";
    case "knowledge": return "#f59e0b";
    case "transform": return "#14b8a6";
    case "aggregator": return "#ec4899";
    case "ifElse": return "#f97316";
    case "approval": return "#ef4444";
  }
}

export function needsModel(type: NodeType): boolean {
  return type === "llm" || type === "agent";
}
