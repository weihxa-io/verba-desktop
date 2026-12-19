// 主题：主题色（accent）+ 深浅模式（system/light/dark），跟随系统并支持手动覆盖。
import { commands } from "../ipc";

export const ACCENTS = ["blue", "indigo", "violet", "emerald", "rose", "orange"] as const;
export type Accent = (typeof ACCENTS)[number];
export type ThemeMode = "system" | "light" | "dark";

export const theme = $state({
  accent: "indigo" as Accent,
  mode: "system" as ThemeMode,
});

const HEX: Record<Accent, string> = {
  blue: "#0a84ff",
  indigo: "#6366f1",
  violet: "#8b5cf6",
  emerald: "#10b981",
  rose: "#f43f5e",
  orange: "#f97316",
};

export function accentHex(): string {
  return HEX[theme.accent];
}

function prefersDark(): boolean {
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

export function applyTheme() {
  const root = document.documentElement;
  root.dataset.accent = theme.accent;
  const dark = theme.mode === "dark" || (theme.mode === "system" && prefersDark());
  root.classList.toggle("dark", dark);
}

export function setAccent(accent: Accent) {
  theme.accent = accent;
  applyTheme();
  void commands.settingsSetThemeAccent(accent);
}

export function setMode(mode: ThemeMode) {
  theme.mode = mode;
  applyTheme();
  void commands.settingsSetThemeMode(mode);
}

export async function initTheme() {
  try {
    const s = await commands.settingsGet();
    theme.accent = (ACCENTS as readonly string[]).includes(s.themeAccent)
      ? (s.themeAccent as Accent)
      : "indigo";
    theme.mode = (["system", "light", "dark"] as readonly string[]).includes(s.themeMode)
      ? (s.themeMode as ThemeMode)
      : "system";
  } catch {
    /* ignore */
  }
  applyTheme();
}

let wired = false;
export async function wireThemeEvents() {
  if (wired) return;
  wired = true;
  const { listen } = await import("@tauri-apps/api/event");
  await listen("theme://changed", (e) => {
    const p = e.payload as { accent?: string; mode?: string };
    if (p.accent && (ACCENTS as readonly string[]).includes(p.accent)) theme.accent = p.accent as Accent;
    if (p.mode) theme.mode = p.mode as ThemeMode;
    applyTheme();
  });
  window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
    if (theme.mode === "system") applyTheme();
  });
}
