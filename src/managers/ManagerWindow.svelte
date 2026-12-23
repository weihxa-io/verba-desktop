<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { commands } from "../ipc";
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { openPath } from "@tauri-apps/plugin-opener";
  import { listen } from "@tauri-apps/api/event";
  import { t, initLang, wireLangEvents } from "../lib/i18n.svelte";
  import { cn, baseName } from "$lib/utils";
  import Icon from "../ui/Icon.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Button from "../ui/Button.svelte";
  import Field from "../ui/Field.svelte";
  import Select from "../ui/Select.svelte";
  import Sheet from "../ui/Sheet.svelte";
  import ConfirmDialog from "../ui/ConfirmDialog.svelte";
  import Stepper from "../ui/Stepper.svelte";

  let { initialTab = "tools" } = $props();

  const tabs = [
    { id: "tools", title: "工具", symbol: "wrench.and.screwdriver" },
    { id: "skills", title: "技能", symbol: "wand.and.stars" },
    { id: "agents", title: "智能体", symbol: "person.2" },
    { id: "mcp", title: "MCP 服务器", symbol: "server.rack" },
    { id: "customtools", title: "自定义工具", symbol: "hammer" },
    { id: "guardrails", title: "护栏", symbol: "shield" },
    { id: "rag", title: "本地知识库", symbol: "books.vertical" },
  ];

  const AGENT_ICONS = [
    "person.crop.circle", "person.2", "bubble.left.and.bubble.right", "text.bubble",
    "magnifyingglass.circle", "chevron.left.forwardslash.chevron.right", "lightbulb",
    "books.vertical", "chart.bar", "wrench.and.screwdriver", "brain.head.profile",
    "sparkles", "globe", "graduationcap", "doc.text", "wand.and.stars",
  ];

  let tab = $state(initialTab);
  let tools: any[] = $state([]);
  let maxLoops = $state(4);
  let customTools: any[] = $state([]);
  let secrets: string[] = $state([]);
  let secretName = $state("");
  let secretValue = $state("");
  let renameOpen = $state(false);
  let renameFrom = $state("");
  let renameTo = $state("");
  let agents: any[] = $state([]);
  let agentSearch = $state("");
  let conversations: any[] = $state([]);
  let chatModels: any[] = $state([]);
  let toolOptions: { name: string; displayName: string }[] = $state([]);
  let skillOptions: { id: string; name: string }[] = $state([]);
  let skills: any[] = $state([]);
  let skillSearch = $state("");
  let skillOn: Record<string, boolean> = $state({});
  let skillEnabled = $state(false);
  let skillAllowScripts = $state(false);
  let skillUserDir = $state("");
  let guardrails: any[] = $state([]);
  let guardrailEnabled = $state(true);
  let mcpServers: any[] = $state([]);
  let mcpTools: any[] = $state([]);
  let mcpStatuses: Record<string, string> = $state({});
  let mcpEnabled = $state(false);
  let rag: any = $state(null);
  let ragProg: { phase: string; current: number; total: number; name: string } | null = $state(null);
  let notice = $state("");
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;
  function showNotice(msg: string) {
    if (!msg) return;
    notice = msg;
    if (noticeTimer) clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => {
      if (notice === msg) notice = "";
    }, 4000);
  }
  let unlisten: (() => void)[] = [];
  let ragQuery = $state("");
  let ragHits: any[] = $state([]);

  let sheet = $state("");
  let ed: any = $state({});
  let skillToolsOpen = $state(false);
  let pendingConfirm = $state<{ title: string; message: string; confirmText: string; run: () => void } | null>(null);
  function confirmPending() {
    const a = pendingConfirm;
    pendingConfirm = null;
    a?.run();
  }
  let genOpen = $state(false);
  let genConv = $state("");
  let genModel = $state("");
  let genFocus = $state("");
  let genBusy = $state(false);
  let genError = $state("");

  async function loadCurrent() {
    if (tab === "tools") {
      tools = await commands.toolList();
      const s = await commands.settingsGet();
      maxLoops = s.toolsMaxLoops;
    } else if (tab === "customtools") {
      customTools = await commands.customtoolList();
      secrets = await commands.customtoolSecretList();
    } else if (tab === "agents") {
      agents = await commands.agentList();
      conversations = await commands.convList();
      chatModels = (await commands.modelList()).filter((m: any) => m.kind === "chat");
      toolOptions = (await commands.toolList()).map((x: any) => ({ name: x.name, displayName: x.displayName }));
      const ss = await commands.skillState();
      skillOptions = ss.skills.map((s: any) => ({ id: s.id, name: s.name }));
    } else if (tab === "skills") {
      const s = await commands.skillState();
      skills = s.skills;
      skillOn = s.on;
      skillEnabled = s.enabled;
      skillAllowScripts = s.allowScripts;
      skillUserDir = s.userDir;
      // 技能编辑弹窗的「限定工具」选择器需要工具清单
      toolOptions = (await commands.toolList()).map((x: any) => ({ name: x.name, displayName: x.displayName }));
      conversations = await commands.convList();
      chatModels = (await commands.modelList()).filter((m: any) => m.kind === "chat");
    } else if (tab === "guardrails") {
      guardrails = await commands.guardrailList();
      guardrailEnabled = await commands.guardrailEnabled();
    } else if (tab === "mcp") {
      const s = await commands.mcpList();
      mcpServers = s.servers;
      mcpTools = s.tools;
      mcpStatuses = s.statuses;
      mcpEnabled = s.enabled;
    } else if (tab === "rag") rag = await commands.ragState();
  }
  onMount(async () => {
    await initLang();
    await wireLangEvents();
    unlisten.push(
      await listen("rag://progress", (e) => {
        const p = e.payload as { phase: string; current: number; total: number; name: string };
        ragProg = p;
      }),
    );
    unlisten.push(
      await listen("rag://done", async (e) => {
        const p = e.payload as { status?: string; changed?: number };
        ragProg = null;
        if (p?.status) showNotice(p.status);
        if (tab === "rag") await loadCurrent();
      }),
    );
    unlisten.push(
      await listen("models://changed", async () => {
        // 智能体编辑器/知识库标签会用到模型列表，变更时刷新
        if (tab === "agents" || tab === "rag") await loadCurrent();
      }),
    );
    await loadCurrent();
  });
  $effect(() => {
    void tab;
    void loadCurrent();
  });
  onDestroy(() => {
    unlisten.forEach((u) => u());
    if (noticeTimer) clearTimeout(noticeTimer);
  });

  const ragBusy = $derived(!!ragProg || !!rag?.indexing);

  async function setTool(name: string, enabled: boolean) { await commands.toolSetEnabled(name, enabled); await loadCurrent(); }
  async function setPolicy(name: string, policy: string) { await commands.toolSetPolicy(name, policy as "auto" | "ask" | "deny"); await loadCurrent(); }
  async function setMaxLoops(v: number) { maxLoops = Math.min(50, Math.max(1, v)); await commands.toolSetMaxLoops(maxLoops); }

  async function setSkillEnabled(v: boolean) { skillEnabled = v; await commands.skillSetEnabled(v); }
  async function setSkillOn(id: string, v: boolean) { await commands.skillSetOn(id, v); await loadCurrent(); }
  async function setAllowScripts(v: boolean) { skillAllowScripts = v; await commands.skillSetAllowScripts(v); }
  function editSkill(s: any) { ed = { ...s }; skillToolsOpen = false; sheet = "skill"; }
  function newSkill() { ed = { id: `skill-${Date.now()}`, name: "", description: "", instructions: "", source: "user", resources: [], declaredTools: null }; skillToolsOpen = false; sheet = "skill"; }
  async function saveSkill() {
    await commands.skillWrite(ed.id, ed.name, ed.description, ed.instructions, Array.isArray(ed.declaredTools) ? ed.declaredTools : null);
    sheet = "";
    await loadCurrent();
  }
  async function exportSkill(id: string) {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const target = await save({ title: t("导出技能"), defaultPath: `${id}` });
    if (typeof target === "string") {
      await commands.skillExport(id, target);
      showNotice(t("已导出技能"));
    }
  }
  function delSkill(id: string) {
    pendingConfirm = { title: t("删除技能？"), message: t("此操作无法撤销。"), confirmText: t("删除"), run: async () => { await commands.skillDelete(id); await loadCurrent(); } };
  }
  async function duplicateSkill() {
    const newId = `skill-${Date.now()}`;
    await commands.skillWrite(newId, `${ed.name}（副本）`, ed.description, ed.instructions, null);
    sheet = "";
    await loadCurrent();
  }
  function importSkill() {
    void openDialog({ multiple: false, filters: [{ name: "SKILL.md", extensions: ["md", "markdown"] }] }).then(async (f) => {
      if (typeof f === "string") {
        await commands.skillImport(f);
        await loadCurrent();
      }
    });
  }
  function importSkillFolder() {
    void openDialog({ directory: true, multiple: false }).then(async (d) => {
      if (typeof d === "string") {
        await commands.skillImport(d);
        await loadCurrent();
      }
    });
  }
  let importUrlOpen = $state(false);
  let importUrl = $state("");
  let importBusy = $state(false);
  async function doImportUrl() {
    if (!importUrl.trim()) return;
    importBusy = true;
    try {
      await commands.skillImportUrl(importUrl.trim());
      importUrlOpen = false;
      importUrl = "";
      await loadCurrent();
      showNotice(t("已导入技能"));
    } catch (e) {
      showNotice(String(e));
    }
    importBusy = false;
  }
  let skGenOpen = $state(false);
  let skGenConv = $state("");
  let skGenModel = $state("");
  let skGenFocus = $state("");
  let skGenBusy = $state(false);
  let skGenError = $state("");
  function openSkillGenerate() {
    skGenConv = conversations[0]?.id ?? "";
    skGenModel = chatModels[0]?.id ?? "";
    skGenFocus = "";
    skGenError = "";
    skGenOpen = true;
  }
  async function runSkillGenerate() {
    if (!skGenConv || !skGenModel) return;
    skGenBusy = true;
    skGenError = "";
    try {
      const d: any = await commands.skillGenerate(skGenConv, skGenModel, skGenFocus);
      ed = { id: `skill-${Date.now()}`, name: d.name, description: d.description, instructions: d.instructions, source: "user", resources: [] };
      skGenOpen = false;
      sheet = "skill";
    } catch (e) {
      skGenError = String(e);
    }
    skGenBusy = false;
  }
  async function refreshSkillEditor() {
    const s = await commands.skillState();
    skills = s.skills;
    const cur = s.skills.find((x: any) => x.id === ed.id);
    if (cur) ed = { ...ed, resources: cur.resources };
  }
  async function addSkillResource() {
    if (!ed?.id || ed.source !== "user") return;
    const f = await openDialog({ multiple: false });
    if (typeof f === "string") {
      try {
        const content = await commands.readTextFile(f);
        await commands.skillWriteResource(ed.id, baseName(f), content);
        await refreshSkillEditor();
      } catch (e) {
        showNotice(String(e));
      }
    }
  }
  function delSkillResource(name: string) {
    if (!ed?.id) return;
    const id = ed.id;
    pendingConfirm = { title: t("删除该资源？"), message: t("此操作无法撤销。"), confirmText: t("删除"), run: async () => { await commands.skillDeleteResource(id, name); await refreshSkillEditor(); } };
  }

  // ---------- 智能体 ----------
  function emptyAgentDraft() {
    return {
      id: crypto.randomUUID(), name: "", symbol: "person.crop.circle", systemPrompt: "",
      modelConfigID: null as string | null, limitTools: false, toolIDs: [] as string[],
      limitSkills: false, skillIDs: [] as string[], delegation: false,
      overrideModelPrompt: false, isBuiltin: false,
    };
  }
  function newAgent() { ed = emptyAgentDraft(); sheet = "agent"; }
  function editAgent(a: any) {
    ed = {
      ...a,
      limitTools: a.toolIDs != null,
      toolIDs: (a.toolIDs ?? []) as string[],
      limitSkills: a.skillIDs != null,
      skillIDs: (a.skillIDs ?? []) as string[],
    };
    sheet = "agent";
  }
  function toggleId(list: string[], id: string): string[] {
    return list.includes(id) ? list.filter((x) => x !== id) : [...list, id];
  }
  async function saveAgent() {
    await commands.agentUpsert({
      id: ed.id, name: ed.name, symbol: ed.symbol, systemPrompt: ed.systemPrompt,
      modelConfigID: ed.modelConfigID || null,
      toolIDs: ed.limitTools ? ed.toolIDs : null,
      skillIDs: ed.limitSkills ? ed.skillIDs : null,
      delegation: ed.delegation,
      overrideModelPrompt: ed.overrideModelPrompt, isBuiltin: false,
    });
    sheet = ""; await loadCurrent();
  }
  function delAgent(id: string) {
    pendingConfirm = { title: t("删除智能体？"), message: t("该操作无法撤销，引用它的会话将回退为普通对话。"), confirmText: t("删除"), run: async () => { await commands.agentDelete(id); await loadCurrent(); } };
  }
  async function duplicateAgent(a: any) { await commands.agentDuplicate(a.id); sheet = ""; await loadCurrent(); }
  async function exportAgent(a: any) {
    const target = await saveDialog({ defaultPath: `${a.name}.json` });
    if (typeof target === "string") await commands.agentExport(target, a);
  }
  async function importAgent() {
    const f = await openDialog({ multiple: false, filters: [{ name: "JSON", extensions: ["json"] }] });
    if (typeof f === "string") { const a = await commands.agentImport(f); editAgent(a); await loadCurrent(); }
  }
  function openGenerate() { genConv = conversations[0]?.id ?? ""; genModel = chatModels[0]?.id ?? ""; genFocus = ""; genError = ""; genOpen = true; }
  async function runGenerate() {
    if (!genConv || !genModel) return;
    genBusy = true; genError = "";
    try {
      const d: any = await commands.agentGenerate(genConv, genModel, genFocus);
      ed = {
        id: crypto.randomUUID(), name: d.name, symbol: d.symbol, systemPrompt: d.systemPrompt,
        modelConfigID: d.modelConfigId ?? null, limitTools: d.limitTools, toolIDs: d.toolIds ?? [],
        limitSkills: d.limitSkills, skillIDs: d.skillIds ?? [], delegation: d.delegation,
        overrideModelPrompt: d.overrideModelPrompt, isBuiltin: false,
      };
      genOpen = false; sheet = "agent";
    } catch (e) {
      genError = String(e);
    }
    genBusy = false;
  }
  function newGuardrail() { ed = { id: crypto.randomUUID(), name: "", pattern: "", isRegex: false, scope: "both", action: "warn", enabled: true }; sheet = "guardrail"; }
  function editGuardrail(g: any) { ed = { ...g }; sheet = "guardrail"; }
  async function saveGuardrail() { await commands.guardrailUpsert(ed); sheet = ""; await loadCurrent(); }
  function delGuardrail(id: string) {
    pendingConfirm = { title: t("删除护栏？"), message: t("此操作无法撤销。"), confirmText: t("删除"), run: async () => { await commands.guardrailDelete(id); await loadCurrent(); } };
  }

  function linesToMap(text: string, sep: string): Record<string, string> {
    const out: Record<string, string> = {};
    for (const line of text.split("\n")) { const i = line.indexOf(sep); if (i > 0) out[line.slice(0, i).trim()] = line.slice(i + sep.length).trim(); }
    return out;
  }
  function newMcp() { ed = { id: crypto.randomUUID(), name: "", transport: "stdio", command: "", url: "", enabled: true, argsText: "", envText: "", headersText: "" }; sheet = "mcp"; }
  function editMcp(s: any) { ed = { ...s, argsText: (s.args ?? []).join("\n"), envText: Object.entries(s.env ?? {}).map(([k, v]) => `${k}=${v}`).join("\n"), headersText: Object.entries(s.headers ?? {}).map(([k, v]) => `${k}: ${v}`).join("\n") }; sheet = "mcp"; }
  async function saveMcp() { await commands.mcpUpsert({ id: ed.id, name: ed.name, transport: ed.transport, command: ed.command, args: ed.argsText.split("\n").map((l: string) => l.trim()).filter(Boolean), env: linesToMap(ed.envText, "="), url: ed.url, headers: linesToMap(ed.headersText, ":"), enabled: ed.enabled }); sheet = ""; await loadCurrent(); }
  function delMcp(id: string) {
    pendingConfirm = { title: t("删除 MCP 服务器？"), message: t("此操作无法撤销。"), confirmText: t("删除"), run: async () => { await commands.mcpDelete(id); await loadCurrent(); } };
  }
  async function toggleMcp() { await commands.mcpSetEnabled(!mcpEnabled); await loadCurrent(); }
  async function refreshMcp() { await commands.mcpRefresh(); await loadCurrent(); }

  function newCustom() { ed = { id: crypto.randomUUID(), name: "", description: "", kind: "http", parametersSchema: '{\n  "type": "object",\n  "properties": {}\n}', enabled: true, method: "GET", urlTemplate: "", bodyTemplate: "", responsePath: "", responseLimit: 8000, headersText: "", command: "", argsText: "", workingDirMode: "followWorkspace", fixedWorkingDir: "", useShell: false, timeout: 60 }; sheet = "customtool"; }
  function editCustom(c: any) { ed = { ...c, headersText: Object.entries(c.headers ?? {}).map(([k, v]) => `${k}: ${v}`).join("\n"), argsText: (c.argsTemplate ?? []).join("\n") }; sheet = "customtool"; }
  async function saveCustom() { await commands.customtoolUpsert({ id: ed.id, name: ed.name, description: ed.description, kind: ed.kind, parametersSchema: ed.parametersSchema, enabled: ed.enabled, method: ed.method, urlTemplate: ed.urlTemplate, headers: linesToMap(ed.headersText, ":"), bodyTemplate: ed.bodyTemplate, responsePath: ed.responsePath, responseLimit: Number(ed.responseLimit) || 8000, command: ed.command, argsTemplate: ed.argsText.split("\n").map((l: string) => l.trim()).filter(Boolean), workingDirMode: ed.workingDirMode, fixedWorkingDir: ed.fixedWorkingDir, useShell: ed.useShell, timeout: Number(ed.timeout) || 60 }); sheet = ""; await loadCurrent(); }
  function delCustom(id: string) {
    pendingConfirm = { title: t("删除自定义工具？"), message: t("此操作无法撤销。"), confirmText: t("删除"), run: async () => { await commands.customtoolDelete(id); await loadCurrent(); } };
  }
  async function toggleCustom(c: any) { await commands.customtoolUpsert({ ...c, enabled: !c.enabled }); await loadCurrent(); }
  async function testCustom() { try { ed.testResult = await commands.customtoolTest(ed); } catch (e) { ed.testResult = String(e); } ed = ed; }
  async function addSecret() { if (!secretName.trim()) return; await commands.customtoolSecretSet(secretName.trim(), secretValue); secretName = ""; secretValue = ""; await loadCurrent(); }
  function startRenameSecret(nm: string) { renameFrom = nm; renameTo = nm; renameOpen = true; }
  async function confirmRenameSecret() {
    if (renameTo.trim() && renameTo.trim() !== renameFrom) {
      await commands.customtoolSecretRename(renameFrom, renameTo.trim());
      await loadCurrent();
    }
    renameOpen = false;
  }
  function delSecret(name: string) {
    pendingConfirm = { title: t("删除命名密钥？"), message: t("此操作无法撤销。"), confirmText: t("删除"), run: async () => { await commands.customtoolSecretDelete(name); await loadCurrent(); } };
  }


  async function ragSetEnabled(v: boolean) { await commands.ragSetEnabled(v); await loadCurrent(); }
  async function ragSetEmbedding(id: string) { await commands.ragSetEmbeddingModel(id || null); await loadCurrent(); }
  async function ragSetOcr(v: boolean) { await commands.ragSetOcr(v); await loadCurrent(); }
  async function ragSetMinScore(v: number) { await commands.ragSetMinScore(v); rag = { ...rag, minScore: v }; }
  async function ragImportFile() { const f = await openDialog({ multiple: true }); if (Array.isArray(f) && f.length) { await commands.ragImportFiles(f); await loadCurrent(); } }
  async function ragImportFolder(kind: "folder" | "obsidian") { const d = await openDialog({ directory: true, multiple: false }); if (typeof d === "string") { await commands.ragImportFolder(d, kind); await loadCurrent(); } }
  async function ragRefresh(rootId?: string) { await commands.ragRefresh(rootId ?? null); await loadCurrent(); }
  function ragClear() {
    pendingConfirm = { title: t("清空全部知识库索引？"), message: t("将删除全部已索引内容，此操作无法撤销。"), confirmText: t("清空"), run: async () => { await commands.ragClear(); await loadCurrent(); } };
  }
  function ragRemoveRoot(id: string) {
    pendingConfirm = { title: t("移除该目录？"), message: t("将从知识库移除该目录及其索引，此操作无法撤销。"), confirmText: t("移除"), run: async () => { await commands.ragRemoveRoot(id); await loadCurrent(); } };
  }
  function ragRemoveFile(source: string) {
    pendingConfirm = { title: t("移除该文件？"), message: t("将从知识库移除该文件索引，此操作无法撤销。"), confirmText: t("移除"), run: async () => { await commands.ragRemoveFile(source); await loadCurrent(); } };
  }
  async function ragSearch() { if (!ragQuery.trim()) return; ragHits = await commands.ragSearch(ragQuery.trim(), 5); }
  async function ragSaveNote(source: string) { const target = await saveDialog({ defaultPath: "note.md" }); if (typeof target === "string") await commands.ragSaveNoteFile(source, target); }
  function filesForRoot(rootId: string) { return rag?.files?.filter((f: any) => f.rootID === rootId) ?? []; }
  function rootTitle(root: any) {
    if (root.kind === "note") return t("会话整理");
    if (root.kind === "file") return baseName(root.path);
    return root.path;
  }
  function rootIcon(root: any) {
    return root.kind === "obsidian" ? "square.stack.badge.plus" : root.kind === "note" ? "doc.text" : root.kind === "file" ? "doc.text" : "folder";
  }

  const itemCls = "flex items-center gap-2.5 border-b border-border px-3.5 py-2 text-[13px] last:border-b-0";
  const cardCls = "flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm";
  const cardRowCls = "flex min-h-[40px] items-center justify-between gap-2 border-b border-border px-3.5 text-[13px] last:border-b-0";
  const headCls = "flex items-center gap-2";
  const dim = "text-[11px] text-muted-foreground";
  const filteredAgents = $derived.by(() => {
    const q = agentSearch.trim().toLowerCase();
    return agents.filter((a) => !q || a.name.toLowerCase().includes(q) || a.systemPrompt.toLowerCase().includes(q));
  });
  const userAgents = $derived(filteredAgents.filter((a) => !a.isBuiltin));
  const builtinAgents = $derived(filteredAgents.filter((a) => a.isBuiltin));
  const filteredSkills = $derived.by(() => {
    const q = skillSearch.trim().toLowerCase();
    return skills.filter((s) => !q || s.name.toLowerCase().includes(q) || (s.description ?? "").toLowerCase().includes(q) || s.id.toLowerCase().includes(q));
  });
  function modelName(id: string | null) { return id ? chatModels.find((m) => m.id === id)?.displayName ?? null : null; }
</script>

<div class="flex h-full min-h-0">
  <nav class="flex w-[180px] flex-none flex-col gap-0.5 overflow-y-auto border-r border-border bg-muted p-2.5">
    {#each tabs as tb (tb.id)}
      <button class={cn("flex items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-[13px] hover:bg-accent", tab === tb.id && "bg-primary/12")} onclick={() => (tab = tb.id)}>
        <Icon name={tb.symbol} size={15} />
        <span>{t(tb.title)}</span>
      </button>
    {/each}
  </nav>

  <div class="h-full min-w-0 flex-1 overflow-y-auto">
    <div class="flex flex-col gap-6 px-6 py-5">
    {#if tab === "tools"}
      <div class={headCls}><h2 class="text-[15px] font-semibold">{t("工具")}</h2></div>
      <div class={cardCls}>
        {#each tools as tl (tl.name)}
          <div class={itemCls}>
            <Toggle checked={tl.enabled} onchange={(v) => setTool(tl.name, v)} />
            <span class="flex-1">{tl.displayName}</span>
            <span class={dim}>{tl.name}</span>
            <select class="h-8 rounded-md border border-input bg-background px-2 text-[12px] outline-none focus-visible:ring-2 focus-visible:ring-ring/35" value={tl.policy} onchange={(e) => setPolicy(tl.name, (e.target as HTMLSelectElement).value)}>
              <option value="auto">{t("自动")}</option>
              <option value="ask">{t("询问")}</option>
              <option value="deny">{t("禁止")}</option>
            </select>
          </div>
        {/each}
        <div class={cardRowCls}>
          <span class="text-[13px]">{t("工具调用最大轮数")}</span>
          <Stepper value={maxLoops} min={1} max={50} onchange={setMaxLoops} />
        </div>
      </div>
      <div class={cn(dim, "px-1")}>{t("「询问」会在每次调用前弹确认；「禁止」直接拦截。")}</div>
    {:else if tab === "skills"}
      <div class={headCls}>
        <h2 class="text-[15px] font-semibold">{t("技能")}</h2>
        <span class="flex-1"></span>
        <input class="h-8 w-40 rounded-md border border-input bg-background px-2 text-[12px] outline-none focus-visible:ring-2 focus-visible:ring-ring/35" placeholder={t("搜索技能")} bind:value={skillSearch} />
        <Button variant="primary" onclick={newSkill}><Icon name="plus" size={14} /> {t("添加")}</Button>
        <Button onclick={openSkillGenerate} disabled={conversations.length === 0 || chatModels.length === 0}><Icon name="sparkles" size={14} /> {t("从会话生成")}</Button>
        <Button onclick={importSkill}><Icon name="arrow.up" size={14} /> {t("导入")}</Button>
        <Button onclick={importSkillFolder}>{t("从文件夹导入")}</Button>
        <Button onclick={() => (importUrlOpen = true)}>{t("从链接导入")}</Button>
      </div>
      <div class={cardCls}>
        <div class={cardRowCls}><span>{t("启用智能体技能")}</span><Toggle checked={skillEnabled} onchange={setSkillEnabled} /></div>
        {#if skillEnabled}
          <div class={cardRowCls}><span>{t("允许运行技能脚本")}</span><Toggle checked={skillAllowScripts} onchange={setAllowScripts} /></div>
          <div class={cn(cardRowCls, "justify-start")}><Button onclick={() => openPath(skillUserDir)}>{t("打开技能目录")}</Button></div>
        {/if}
        {#each filteredSkills as s (s.id)}
          <div class={itemCls}>
            <Toggle checked={skillOn[s.id] !== false} onchange={(v) => setSkillOn(s.id, v)} />
            <span class="flex-1">{s.name}</span>
            <span class="max-w-[40%] truncate text-[11px] text-muted-foreground">{s.description}</span>
            <IconButton name="pencil" size={13} title={t("编辑")} onclick={() => editSkill(s)} />
            <IconButton name="arrow.up" size={13} title={t("导出")} onclick={() => exportSkill(s.id)} />
            {#if s.source === "user"}<IconButton name="trash" size={13} title={t("删除")} danger onclick={() => delSkill(s.id)} />{/if}
          </div>
        {/each}
      </div>
    {:else if tab === "agents"}
      <div class={headCls}>
        <h2 class="text-[15px] font-semibold">{t("智能体")}</h2>
        <span class="flex-1"></span>
        <input class="h-8 w-40 rounded-md border border-input bg-background px-2 text-[12px] outline-none focus-visible:ring-2 focus-visible:ring-ring/35" placeholder={t("搜索智能体")} bind:value={agentSearch} />
        <Button variant="primary" onclick={newAgent}><Icon name="plus" size={14} /> {t("新建")}</Button>
        <Button onclick={openGenerate} disabled={conversations.length === 0 || chatModels.length === 0}><Icon name="sparkles" size={14} /> {t("从会话生成")}</Button>
        <Button onclick={importAgent}><Icon name="arrow.up" size={14} /> {t("导入")}</Button>
      </div>
      {#if agents.length === 0}
        <div class="flex flex-col items-center gap-2 pt-12 text-[13px] text-muted-foreground">
          <Icon name="person.2" size={28} />
          <span>{t("还没有智能体")}</span>
        </div>
      {:else}
        {#if userAgents.length}
          <div class={cardCls}>
            <div class="bg-muted/60 px-3.5 py-1.5 text-[11px] font-semibold tracking-wide text-muted-foreground">{t("自定义")}</div>
            {#each userAgents as a (a.id)}
              <button class={cn(itemCls, "text-left hover:bg-accent")} onclick={() => editAgent(a)}>
                <Icon name={a.symbol} size={16} />
                <span class="flex-1 truncate">{a.name}</span>
                {#if a.delegation}<span class="rounded-full bg-foreground/[0.06] px-1.5 py-0.5 text-[11px] text-muted-foreground">{t("委派")}</span>{/if}
                {#if modelName(a.modelConfigID)}<span class="rounded-full bg-foreground/[0.06] px-1.5 py-0.5 text-[11px] text-muted-foreground">{modelName(a.modelConfigID)}</span>{/if}
              </button>
            {/each}
          </div>
        {/if}
        {#if builtinAgents.length}
          <div class={cardCls}>
            <div class="bg-muted/60 px-3.5 py-1.5 text-[11px] font-semibold tracking-wide text-muted-foreground">{t("内置")}</div>
            {#each builtinAgents as a (a.id)}
              <button class={cn(itemCls, "text-left hover:bg-accent")} onclick={() => editAgent(a)}>
                <Icon name={a.symbol} size={16} />
                <span class="flex-1 truncate">{a.name}</span>
                {#if a.delegation}<span class="rounded-full bg-foreground/[0.06] px-1.5 py-0.5 text-[11px] text-muted-foreground">{t("委派")}</span>{/if}
              </button>
            {/each}
          </div>
        {/if}
      {/if}
    {:else if tab === "guardrails"}
      <div class={headCls}>
        <h2 class="text-[15px] font-semibold">{t("护栏")}</h2>
        <span class="flex-1"></span>
        <Button variant="primary" onclick={newGuardrail}><Icon name="plus" size={14} /> {t("添加规则")}</Button>
      </div>
      <div class={cardCls}>
        <div class={cardRowCls}><span>{t("启用护栏")}</span><Toggle checked={guardrailEnabled} onchange={async (v) => { guardrailEnabled = v; await commands.guardrailSetEnabled(v); }} /></div>
        {#each guardrails as g (g.id)}
          <div class={itemCls}>
            <Toggle checked={g.enabled} onchange={async (v) => { await commands.guardrailUpsert({ ...g, enabled: v }); await loadCurrent(); }} />
            <span class="flex-1">{g.name}</span>
            <span class="max-w-[30%] truncate text-[11px] text-muted-foreground">{g.pattern}</span>
            <span class={dim}>{g.scope}/{g.action}</span>
            <IconButton name="pencil" size={13} title={t("编辑")} onclick={() => editGuardrail(g)} />
            <IconButton name="trash" size={13} title={t("删除")} danger onclick={() => delGuardrail(g.id)} />
          </div>
        {/each}
        {#if guardrails.length === 0}<div class="px-3.5 py-2 text-[11px] text-muted-foreground">{t("暂无规则")}</div>{/if}
      </div>
    {:else if tab === "mcp"}
      <div class={headCls}>
        <h2 class="text-[15px] font-semibold">{t("MCP 服务器")}</h2>
        <span class="flex-1"></span>
        <Button onclick={refreshMcp}>{t("刷新连接")}</Button>
        <Button variant="primary" onclick={newMcp}><Icon name="plus" size={14} /> {t("添加")}</Button>
      </div>
      <div class={cardCls}>
        <div class={cardRowCls}><span>{t("启用MCP")}</span><Toggle checked={mcpEnabled} onchange={toggleMcp} /></div>
        {#each mcpServers as s (s.id)}
          <div class={itemCls}>
            <span class="flex-1">{s.name}</span>
            <span class={dim}>{s.transport} · {mcpStatuses[s.id] ?? ""}</span>
            <IconButton name="pencil" size={13} title={t("编辑")} onclick={() => editMcp(s)} />
            <IconButton name="trash" size={13} title={t("删除")} danger onclick={() => delMcp(s.id)} />
          </div>
          {#each mcpTools.filter((x) => x.serverName === s.name) as t2 (t2.exposedName)}
            <div class="flex items-center gap-2 border-b border-border bg-muted/40 py-1.5 pl-7 pr-3.5 text-[12px] last:border-b-0">
              <Icon name="wrench.and.screwdriver" size={12} />
              <span class="font-medium">{t2.toolName}</span>
              <span class="min-w-0 flex-1 truncate text-muted-foreground" title={t2.description}>{t2.description}</span>
            </div>
          {/each}
        {/each}
        {#if mcpServers.length === 0}<div class="px-3.5 py-2 text-[11px] text-muted-foreground">{t("暂无MCP服务器")}</div>{/if}
      </div>
    {:else if tab === "customtools"}
      <div class={headCls}>
        <h2 class="text-[15px] font-semibold">{t("自定义工具")}</h2>
        <span class="flex-1"></span>
        <Button variant="primary" onclick={newCustom}><Icon name="plus" size={14} /> {t("添加")}</Button>
      </div>
      <div class={cardCls}>
        {#each customTools as c (c.id)}
          <div class={itemCls}>
            <Toggle checked={c.enabled} onchange={() => toggleCustom(c)} />
            <span class="flex-1">{c.name}</span>
            <span class={dim}>{c.kind === "http" ? "HTTP" : t("命令")}</span>
            <IconButton name="pencil" size={13} title={t("编辑")} onclick={() => editCustom(c)} />
            <IconButton name="trash" size={13} title={t("删除")} danger onclick={() => delCustom(c.id)} />
          </div>
        {/each}
        {#if customTools.length === 0}<div class="px-3.5 py-2 text-[11px] text-muted-foreground">{t("暂无自定义工具")}</div>{/if}
      </div>
      <div class={headCls}><h2 class="text-[15px] font-semibold">{t("命名密钥")}</h2></div>
      <div class={cardCls}>
        <div class="flex items-end gap-2 px-3.5 py-2.5">
          <Field bind:value={secretName} placeholder={t("名称")} />
          <Field bind:value={secretValue} type="password" placeholder="Value" />
          <Button onclick={addSecret}>{t("保存")}</Button>
        </div>
        {#each secrets as nm (nm)}
          <div class={itemCls}><span class="flex-1">{nm}</span>
            <IconButton name="pencil" size={13} title={t("重命名")} onclick={() => startRenameSecret(nm)} />
            <IconButton name="trash" size={13} title={t("删除")} danger onclick={() => delSecret(nm)} />
          </div>
        {/each}
      </div>
      <Sheet open={renameOpen} title={t("重命名密钥")} width={400} onClose={() => (renameOpen = false)}>
        <Field bind:value={renameTo} placeholder={t("名称")} />
        <div slot="footer" class="flex items-center gap-2">
          <Button onclick={() => (renameOpen = false)}>{t("取消")}</Button>
          <Button variant="primary" onclick={confirmRenameSecret}>{t("保存")}</Button>
        </div>
      </Sheet>
    {:else if tab === "rag"}
      <div class={headCls}>
        <h2 class="text-[15px] font-semibold">{t("本地知识库")}</h2>
        <span class="flex-1"></span>
        <Button onclick={ragImportFile} disabled={!rag?.embeddingModels?.length || ragBusy}><Icon name="plus" size={14} /> {t("添加文件")}</Button>
        <Button onclick={() => ragImportFolder("folder")} disabled={!rag?.embeddingModels?.length || ragBusy}>{t("添加目录")}</Button>
        <Button onclick={() => ragImportFolder("obsidian")} disabled={!rag?.embeddingModels?.length || ragBusy}>{t("添加Obsidian仓库")}</Button>
        <Button onclick={() => ragRefresh()} disabled={!rag?.roots?.length || ragBusy}>{t("刷新全部")}</Button>
        <Button variant="destructive" onclick={ragClear} disabled={!rag?.totalChunks || ragBusy}>{t("清空")}</Button>
      </div>
      {#if rag}
        <div class={cardCls}>
          <div class={cardRowCls}><span>{t("启用本地知识库（检索后注入上下文）")}</span><Toggle checked={rag.enabled} onchange={ragSetEnabled} /></div>
          <div class={cardRowCls}><span>{t("对图片做 OCR（导入更慢，图片文字可被检索）")}</span><Toggle checked={rag.ocrImages} onchange={ragSetOcr} /></div>
          <div class="flex items-center gap-2.5 border-b border-border px-3.5 py-2.5">
            <span class="text-[11px] text-muted-foreground">{t("相似度阈值")}</span>
            <input type="range" min="0" max="1" step="0.05" value={rag.minScore ?? 0.5} oninput={(e) => ragSetMinScore(Number((e.target as HTMLInputElement).value))} class="flex-1" />
            <span class="w-9 text-right text-[11px] tabular-nums text-muted-foreground">{(rag.minScore ?? 0.5).toFixed(2)}</span>
          </div>
          <div class="border-b border-border px-3.5 py-2 text-[11px] text-muted-foreground">{t("只有匹配度 ≥ 该值才会自动注入/命中；越高越严格（默认 0.5）。")}</div>
          <div class={cardRowCls}>
            <span class="text-[13px]">{t("向量模型")}</span>
            <select class="h-8 w-56 rounded-md border border-input bg-background px-2 text-[13px] outline-none focus-visible:ring-2 focus-visible:ring-ring/35" value={rag.embeddingModelId ?? ""} onchange={(e) => ragSetEmbedding((e.target as HTMLSelectElement).value)}>
              <option value="">{t("未选择")}</option>
              {#each rag.embeddingModels as m (m.id)}<option value={m.id}>{m.name}</option>{/each}
            </select>
          </div>
          {#if !rag.embeddingModels.length}
            <div class="px-3.5 pb-2.5 text-[11px] text-destructive">{t("还没有「向量」类型的模型：请到「设置 → 模型」新增一个，类型选「向量」，并填写其服务商的 API Key。")}</div>
          {/if}
          {#if ragProg}
            <div class="border-t border-border px-3.5 py-2.5">
              <div class="flex items-center gap-2 text-[11px] text-muted-foreground">
                <span class="size-3 flex-none animate-spin rounded-full border-2 border-border border-t-primary"></span>
                <span class="flex-none text-foreground">{ragProg.phase === "scanning" ? t("正在扫描…") : t("正在嵌入…")}</span>
                {#if ragProg.total > 0}<span class="flex-none tabular-nums">{ragProg.current}/{ragProg.total}</span>{/if}
                <span class="min-w-0 flex-1 truncate">{ragProg.name}</span>
              </div>
              <div class="mt-1.5 h-1 overflow-hidden rounded-full bg-muted">
                <div
                  class={cn("h-full rounded-full bg-primary transition-[width] duration-200", ragProg.total === 0 && "animate-pulse")}
                  style="width: {ragProg.total > 0 ? Math.round((ragProg.current / ragProg.total) * 100) : 30}%;"
                ></div>
              </div>
            </div>
          {:else if rag.indexing}
            <div class="flex items-center gap-2 border-t border-border px-3.5 py-2 text-[11px] text-muted-foreground"><span class="size-3 animate-spin rounded-full border-2 border-border border-t-primary"></span>{t("正在嵌入…")}</div>
          {/if}
          {#if rag.status}<div class="border-t border-border px-3.5 py-2 text-[11px] text-muted-foreground">{rag.status}</div>{/if}
        </div>

        <div class={headCls}>
          <h2 class="text-[15px] font-semibold">{t("已索引")}</h2>
          {#if rag.roots.length}<span class={dim}>{rag.roots.length} {t("个来源")} · {rag.files.length} {t("个文件")} · {rag.totalChunks} {t("段")}</span>{/if}
        </div>
        <div class={cardCls}>
          {#if rag.roots.length === 0}
            <div class="px-3.5 py-2 text-[11px] text-muted-foreground">{t("知识库为空。点「添加」导入文件、目录或 Obsidian 仓库，将自动分块并嵌入。")}</div>
          {:else}
            {#each rag.roots as root (root.id)}
              <details open class="border-b border-border px-3.5 last:border-b-0">
                <summary class="flex cursor-pointer list-none items-center gap-2 py-2 text-[13px]">
                  <Icon name={rootIcon(root)} size={15} />
                  <span class="min-w-0 flex-1 truncate">{rootTitle(root)}</span>
                  <span class={dim}>{filesForRoot(root.id).length} {t("个文件")}</span>
                  {#if root.kind === "obsidian"}<span class="rounded-full bg-foreground/[0.06] px-1.5 py-0.5 text-[11px] text-muted-foreground">Obsidian</span>{/if}
                  {#if root.kind !== "note"}<IconButton name="arrow.up" size={13} title={t("刷新")} onclick={(e) => { e.preventDefault(); ragRefresh(root.id); }} />{/if}
                  <IconButton name="trash" size={13} title={t("删除")} danger onclick={(e) => { e.preventDefault(); ragRemoveRoot(root.id); }} />
                </summary>
                {#if filesForRoot(root.id).length === 0}
                  <div class="pb-2 pl-7 text-[11px] text-muted-foreground">{t("无文件")}</div>
                {:else}
                  {#each filesForRoot(root.id) as f (f.source)}
                    <div class="flex items-center gap-2 pb-1.5 pl-1 text-[12px]">
                      <Icon name="doc.text" size={13} />
                      <span class="min-w-0 flex-1 truncate">{f.relativePath}</span>
                      <span class={dim}>{f.chunkCount} {t("段")}</span>
                      {#if f.source.startsWith("note://")}<IconButton name="arrow.up" size={13} title={t("另存为文件")} onclick={() => ragSaveNote(f.source)} />{/if}
                      <IconButton name="trash" size={13} title={t("删除")} danger onclick={() => ragRemoveFile(f.source)} />
                    </div>
                  {/each}
                {/if}
              </details>
            {/each}
          {/if}
        </div>

        <div class={cardCls}>
          <div class="flex items-center gap-2 px-3.5 py-2.5">
            <Field bind:value={ragQuery} placeholder={t("检索测试")} />
            <Button onclick={ragSearch}>{t("检索")}</Button>
          </div>
          {#each ragHits as h (h.path)}<div class="truncate border-t border-border px-3.5 py-1 text-[11px] text-muted-foreground">{h.name}（{(h.score ?? 0).toFixed(3)}）</div>{/each}
        </div>
      {/if}
    {/if}
    </div>
  </div>
</div>

{#if notice}
  <div class="fixed right-4 top-4 z-[300] flex max-w-[380px] items-center gap-2 rounded-lg border border-border bg-popover py-2 pl-3 pr-2.5 text-[12px] shadow-lg">
    <Icon name="books.vertical" size={13} />
    <span class="truncate">{notice}</span>
    <button class="inline-flex rounded-full p-0.5 text-muted-foreground hover:bg-accent" onclick={() => (notice = "")}><Icon name="xmark" size={11} /></button>
  </div>
{/if}

<!-- 技能编辑 -->
<Sheet open={importUrlOpen} title={t("从链接导入技能")} width={520} onClose={() => (importUrlOpen = false)}>
  <Field label={t("SKILL.md 直链或 Git 仓库地址")} bind:value={importUrl} placeholder="https://…/SKILL.md 或 https://github.com/owner/repo" />
  <div class="text-[11px] text-muted-foreground">{t("支持 raw SKILL.md 直链，或公开 Git 仓库（浅克隆后取其 SKILL.md）")}</div>
  <div slot="footer" class="flex items-center gap-2">
    <Button onclick={() => (importUrlOpen = false)}>{t("取消")}</Button>
    <Button variant="primary" disabled={importBusy || !importUrl.trim()} onclick={doImportUrl}>{importBusy ? t("导入中…") : t("导入")}</Button>
  </div>
</Sheet>

<Sheet open={sheet === "skill"} title={ed.source === "builtin" ? t("内置只读") : t("技能")} width={560} onClose={() => (sheet = "")}>  <Field label={t("名称")} bind:value={ed.name} />
  <Field label={t("描述")} bind:value={ed.description} />
  <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("指令")}</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px] text-foreground outline-none" bind:value={ed.instructions} rows="10"></textarea></label>
  {#if ed.source !== "builtin"}
    <div class="flex flex-col gap-1.5">
      <div class="flex items-center justify-between text-xs text-muted-foreground">
        <span>{t("限定工具")}</span>
        <Toggle checked={!!ed.declaredTools} onchange={(v) => (ed.declaredTools = v ? [] : null)} />
      </div>
      {#if ed.declaredTools}
        <details class="rounded-md border border-border" bind:open={skillToolsOpen}>
          <summary class="flex cursor-pointer select-none items-center justify-between px-2.5 py-1.5 text-[12px] text-foreground">
            <span>{ed.declaredTools.length} / {toolOptions.length}</span>
            <span class={`transition-transform ${skillToolsOpen ? "rotate-180" : ""}`}><Icon name="chevron.down" size={11} /></span>
          </summary>
          <div class="grid max-h-[170px] grid-cols-2 gap-x-3 overflow-y-auto border-t border-border px-2.5 py-2">
            {#each toolOptions as x (x.name)}
              <label class="flex items-center gap-1.5 text-[11px]" title={x.name}>
                <input
                  type="checkbox"
                  checked={ed.declaredTools.includes(x.name)}
                  onchange={() => {
                    ed.declaredTools = ed.declaredTools.includes(x.name)
                      ? ed.declaredTools.filter((v: string) => v !== x.name)
                      : [...ed.declaredTools, x.name];
                  }}
                />
                <span class="truncate">{x.displayName}</span>
              </label>
            {/each}
          </div>
        </details>
        {#if ed.declaredTools.length === 0}
          <div class="text-[11px] text-muted-foreground">{t("未勾选任何工具（等于禁止调用工具）")}</div>
        {/if}
      {/if}
    </div>
  {/if}
  {#if ed.source === "user"}
    <div class="flex flex-col gap-1.5">
      <div class="flex items-center justify-between">
        <span class="text-xs text-muted-foreground">{t("资源文件")}</span>
        <Button size="sm" onclick={addSkillResource}><Icon name="plus" size={12} /> {t("添加资源")}</Button>
      </div>
      {#each (ed.resources ?? []) as r (r)}
        <div class="flex items-center gap-2 rounded-md border border-border px-2.5 py-1.5 text-[12px]">
          <Icon name="doc.text" size={13} />
          <span class="flex-1 truncate">{r}</span>
          <IconButton name="trash" size={12} title={t("删除")} danger onclick={() => delSkillResource(r)} />
        </div>
      {/each}
    </div>
  {/if}
  <div slot="footer" class="w-full">
    {#if ed.source === "builtin"}
      <div class="flex justify-between">
        <Button onclick={() => (sheet = "")}>{t("关闭")}</Button>
        <Button variant="primary" onclick={duplicateSkill}>{t("复制为自定义")}</Button>
      </div>
    {:else}
      <div class="flex items-center justify-end gap-2">
        <Button onclick={() => (sheet = "")}>{t("取消")}</Button>
        <Button variant="primary" disabled={!ed.name?.trim()} onclick={saveSkill}>{t("保存")}</Button>
      </div>
    {/if}
  </div>
</Sheet>

<!-- 技能：从会话生成 -->
<Sheet open={skGenOpen} title={t("从会话生成")} width={520} onClose={() => (skGenOpen = false)}>
  <Select label={t("选择会话")} value={skGenConv} options={conversations.map((c) => ({ value: c.id, label: c.title }))} onchange={(v) => (skGenConv = v)} />
  <Select label={t("使用模型")} value={skGenModel} options={chatModels.map((m) => ({ value: m.id, label: m.displayName }))} onchange={(v) => (skGenModel = v)} />
  <Field label={t("侧重点")} bind:value={skGenFocus} placeholder={t("例如：把这段对话沉淀成可复用的技能")} />
  {#if skGenError}<div class="text-[11px] text-destructive">{skGenError}</div>{/if}
  <div slot="footer" class="flex items-center gap-2">
    <Button onclick={() => (skGenOpen = false)}>{t("取消")}</Button>
    {#if skGenBusy}<span class="size-3 animate-spin rounded-full border-2 border-border border-t-primary"></span>{/if}
    <Button variant="primary" disabled={skGenBusy || !skGenConv || !skGenModel} onclick={runSkillGenerate}>{t("生成")}</Button>
  </div>
</Sheet>

<!-- 智能体编辑 -->
<Sheet open={sheet === "agent"} title={ed.isBuiltin ? t("内置只读") : t("智能体")} width={600} onClose={() => (sheet = "")}>
  <Field label={t("名称")} bind:value={ed.name} />
  <div class="flex flex-col gap-1.5">
    <span class="text-xs text-muted-foreground">{t("图标")}</span>
    <div class="grid grid-cols-8 gap-2">
      {#each ed.symbol && !AGENT_ICONS.includes(ed.symbol) ? [ed.symbol, ...AGENT_ICONS] : AGENT_ICONS as sym (sym)}
        <button
          class={cn("flex size-[34px] items-center justify-center rounded-md hover:bg-accent", ed.symbol === sym && "bg-primary/12")}
          onclick={() => (ed.symbol = sym)}
          title={sym}
        ><Icon name={sym} size={16} /></button>
      {/each}
    </div>
  </div>
  <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("系统提示词")}</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[12px] text-foreground outline-none" style="font-family:ui-monospace,Menlo,monospace" bind:value={ed.systemPrompt} rows="7"></textarea></label>
  <Select label={t("绑定模型")} value={ed.modelConfigID ?? ""} options={[{ value: "", label: t("跟随会话模型") }, ...chatModels.map((m) => ({ value: m.id, label: m.displayName }))]} onchange={(v) => (ed.modelConfigID = v || null)} />
  <div class="flex items-center justify-between text-[13px]"><span>{t("委派（delegate）：可把子任务交给子代理")}</span><Toggle checked={ed.delegation} onchange={(v) => (ed.delegation = v)} /></div>
  <div class="flex items-center justify-between text-[13px]"><span>{t("覆盖模型提示词")}</span><Toggle checked={ed.overrideModelPrompt} onchange={(v) => (ed.overrideModelPrompt = v)} /></div>
  <div class="flex flex-col gap-1.5">
    <div class="flex items-center justify-between text-[13px]"><span>{t("限定工具")}</span><Toggle checked={ed.limitTools} onchange={(v) => (ed.limitTools = v)} /></div>
    {#if ed.limitTools}
      <div class="grid max-h-[160px] grid-cols-2 gap-x-4 overflow-y-auto">
        {#each toolOptions as tool (tool.name)}
          <label class="flex items-center gap-2 text-[12px]"><input type="checkbox" checked={ed.toolIDs.includes(tool.name)} onchange={() => (ed.toolIDs = toggleId(ed.toolIDs, tool.name))} />{tool.displayName}</label>
        {/each}
      </div>
    {/if}
  </div>
  <div class="flex flex-col gap-1.5">
    <div class="flex items-center justify-between text-[13px]"><span>{t("限定技能")}</span><Toggle checked={ed.limitSkills} onchange={(v) => (ed.limitSkills = v)} /></div>
    {#if ed.limitSkills}
      {#if skillOptions.length === 0}
        <div class="text-[11px] text-muted-foreground">{t("暂无技能")}</div>
      {:else}
        <div class="grid max-h-[160px] grid-cols-2 gap-x-4 overflow-y-auto">
          {#each skillOptions as sk (sk.id)}
            <label class="flex items-center gap-2 text-[12px]"><input type="checkbox" checked={ed.skillIDs.includes(sk.id)} onchange={() => (ed.skillIDs = toggleId(ed.skillIDs, sk.id))} />{sk.name}</label>
          {/each}
        </div>
      {/if}
    {/if}
  </div>
  <div slot="footer" class="w-full">
    {#if ed.isBuiltin}
      <div class="flex justify-between">
        <div class="flex gap-2"><Button onclick={() => (sheet = "")}>{t("关闭")}</Button></div>
        <div class="flex gap-2"><Button onclick={() => exportAgent(ed)}>{t("导出")}</Button><Button variant="primary" onclick={() => duplicateAgent(ed)}>{t("复制为自定义")}</Button></div>
      </div>
    {:else}
      <div class="flex justify-between">
        <Button variant="destructive" onclick={() => delAgent(ed.id)}>{t("删除")}</Button>
        <div class="flex gap-2"><Button onclick={() => (sheet = "")}>{t("取消")}</Button><Button variant="primary" disabled={!ed.name?.trim()} onclick={saveAgent}>{t("保存")}</Button></div>
      </div>
    {/if}
  </div>
</Sheet>

<!-- 从会话生成 -->
<Sheet open={genOpen} title={t("从会话生成")} width={520} onClose={() => (genOpen = false)}>
  <Select label={t("选择会话")} value={genConv} options={conversations.map((c) => ({ value: c.id, label: c.title }))} onchange={(v) => (genConv = v)} />
  <Select label={t("使用模型")} value={genModel} options={chatModels.map((m) => ({ value: m.id, label: m.displayName }))} onchange={(v) => (genModel = v)} />
  <Field label={t("侧重点")} bind:value={genFocus} placeholder={t("例如：把这段对话的角色与方法沉淀成智能体")} />
  {#if genError}<div class="text-[11px] text-destructive">{genError}</div>{/if}
  <div slot="footer" class="flex items-center gap-2">
    <Button onclick={() => (genOpen = false)}>{t("取消")}</Button>
    {#if genBusy}<span class="size-3 animate-spin rounded-full border-2 border-border border-t-primary"></span>{/if}
    <Button variant="primary" disabled={genBusy || !genConv || !genModel} onclick={runGenerate}>{t("生成")}</Button>
  </div>
</Sheet>

<ConfirmDialog open={pendingConfirm !== null} title={pendingConfirm?.title ?? ""} message={pendingConfirm?.message ?? ""} confirmText={pendingConfirm?.confirmText ?? t("删除")} cancelText={t("取消")} destructive onConfirm={confirmPending} onCancel={() => (pendingConfirm = null)} />

<Sheet open={sheet === "guardrail"} title={t("护栏")} width={460} onClose={() => (sheet = "")}>
  <Field label={t("名称")} bind:value={ed.name} />
  <Field label={t("匹配内容")} bind:value={ed.pattern} />
  <div class="flex items-center justify-between text-[13px]"><span>{t("使用正则")}</span><Toggle checked={ed.isRegex} onchange={(v) => (ed.isRegex = v)} /></div>
  <Select label={t("范围")} value={ed.scope} options={[{ value: "input", label: t("输入") }, { value: "output", label: t("输出") }, { value: "both", label: t("输入+输出") }]} onchange={(v) => (ed.scope = v)} />
  <Select label={t("动作")} value={ed.action} options={[{ value: "warn", label: t("提示") }, { value: "block", label: t("拦截") }]} onchange={(v) => (ed.action = v)} />
  <div class="flex items-center justify-between text-[13px]"><span>{t("启用")}</span><Toggle checked={ed.enabled} onchange={(v) => (ed.enabled = v)} /></div>
  <div slot="footer" class="flex items-center gap-2"><Button onclick={() => (sheet = "")}>{t("取消")}</Button><Button variant="primary" disabled={!ed.pattern?.trim()} onclick={saveGuardrail}>{t("保存")}</Button></div>
</Sheet>

<Sheet open={sheet === "mcp"} title={t("MCP 服务器")} width={520} onClose={() => (sheet = "")}>
  <Field label={t("名称")} bind:value={ed.name} />
  <Select label={t("传输")} value={ed.transport} options={[{ value: "stdio", label: "stdio" }, { value: "http", label: "HTTP" }]} onchange={(v) => (ed.transport = v)} />
  {#if ed.transport === "stdio"}
    <Field label={t("命令")} bind:value={ed.command} placeholder="npx" />
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("参数（每行一个）")}</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px] text-foreground" bind:value={ed.argsText} rows="3"></textarea></label>
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>Env（KEY=VALUE 每行）</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px] text-foreground" bind:value={ed.envText} rows="3"></textarea></label>
  {:else}
    <Field label="URL" bind:value={ed.url} />
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>Headers（K: V 每行）</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px] text-foreground" bind:value={ed.headersText} rows="3"></textarea></label>
  {/if}
  <div class="flex items-center justify-between text-[13px]"><span>{t("启用")}</span><Toggle checked={ed.enabled} onchange={(v) => (ed.enabled = v)} /></div>
  <div slot="footer" class="flex items-center gap-2"><Button onclick={() => (sheet = "")}>{t("取消")}</Button><Button variant="primary" disabled={!ed.name?.trim()} onclick={saveMcp}>{t("保存")}</Button></div>
</Sheet>

<Sheet open={sheet === "customtool"} title={t("自定义工具")} width={560} onClose={() => (sheet = "")}>
  <Field label={t("名称")} bind:value={ed.name} />
  <Field label={t("描述")} bind:value={ed.description} />
  <Select label={t("类型")} value={ed.kind} options={[{ value: "http", label: "HTTP" }, { value: "shell", label: t("命令") }]} onchange={(v) => (ed.kind = v)} />
  <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("参数 JSON Schema")}</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px] text-foreground" bind:value={ed.parametersSchema} rows="3"></textarea></label>
  {#if ed.kind === "http"}
    <Select label="Method" value={ed.method} options={["GET","POST","PUT","DELETE","PATCH","HEAD"].map((m) => ({ value: m, label: m }))} onchange={(v) => (ed.method = v)} />
    <Field label="URL 模板" bind:value={ed.urlTemplate} placeholder={"https://api/{city}?k={{secret:key}}"} />
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>Headers（K: V 每行）</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px] text-foreground" bind:value={ed.headersText} rows="2"></textarea></label>
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>Body 模板</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px] text-foreground" bind:value={ed.bodyTemplate} rows="3"></textarea></label>
    <Field label={t("响应提取路径")} bind:value={ed.responsePath} placeholder="data.items[0].title" />
    <Field label={t("响应长度上限")} bind:value={ed.responseLimit} type="number" />
  {:else}
    <Field label={t("命令")} bind:value={ed.command} placeholder="/bin/echo 或 echo" />
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("参数（每行一个）")}</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px] text-foreground" bind:value={ed.argsText} rows="2"></textarea></label>
    <Select label={t("工作目录")} value={ed.workingDirMode} options={[{ value: "followWorkspace", label: t("跟随会话工作区") }, { value: "home", label: t("主目录") }, { value: "fixed", label: t("固定目录") }]} onchange={(v) => (ed.workingDirMode = v)} />
    {#if ed.workingDirMode === "fixed"}<Field label={t("固定目录")} bind:value={ed.fixedWorkingDir} />{/if}
    <div class="flex items-center justify-between text-[13px]"><span>{t("经 shell 执行")}</span><Toggle checked={ed.useShell} onchange={(v) => (ed.useShell = v)} /></div>
    <Field label={t("超时（秒）")} bind:value={ed.timeout} type="number" />
  {/if}
  <div class="flex items-center gap-3 text-[13px]"><span>{t("启用")}</span><Toggle checked={ed.enabled} onchange={(v) => (ed.enabled = v)} /><Button onclick={testCustom}>{t("测试")}</Button></div>
  {#if ed.testResult}<pre class="max-h-[160px] overflow-auto whitespace-pre-wrap rounded-md bg-muted p-2 text-[12px]">{ed.testResult}</pre>{/if}
  <div slot="footer" class="flex items-center gap-2"><Button onclick={() => (sheet = "")}>{t("取消")}</Button><Button variant="primary" disabled={!ed.name?.trim()} onclick={saveCustom}>{t("保存")}</Button></div>
</Sheet>

