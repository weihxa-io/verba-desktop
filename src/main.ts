import { mount } from "svelte";
import "./app.css";
import "@xyflow/svelte/dist/style.css";
import Shell from "./shell/Shell.svelte";
import SettingsWindow from "./managers/SettingsWindow.svelte";
import ManagerWindow from "./managers/ManagerWindow.svelte";
import UsageWindow from "./managers/UsageWindow.svelte";
import AboutWindow from "./managers/AboutWindow.svelte";
import WorkflowHistoryWindow from "./managers/WorkflowHistoryWindow.svelte";
import WorkflowHelpWindow from "./managers/WorkflowHelpWindow.svelte";
import ImageViewerWindow from "./managers/ImageViewerWindow.svelte";

import { applyTheme, initTheme, wireThemeEvents } from "./lib/theme.svelte";

applyTheme();
void (async () => {
  await wireThemeEvents();
  await initTheme();
})();

const params = new URLSearchParams(window.location.search);
const which = params.get("window") ?? "main";
const tab = params.get("tab") ?? "tools";
const target = document.getElementById("app")!;

switch (which) {
  case "settings":
    mount(SettingsWindow, { target });
    break;
  case "manager":
    mount(ManagerWindow, { target, props: { initialTab: tab } });
    break;
  case "usage":
    mount(UsageWindow, { target });
    break;
  case "about":
    mount(AboutWindow, { target });
    break;
  case "workflow-history":
    mount(WorkflowHistoryWindow, { target });
    break;
  case "workflow-help":
    mount(WorkflowHelpWindow, { target });
    break;
  case "image-viewer":
    mount(ImageViewerWindow, { target });
    break;
  default:
    mount(Shell, { target });
}
