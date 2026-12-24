<script lang="ts">
  import { onMount } from "svelte";
  import { commands } from "../ipc";
  import type { Provider_Serialize, ModelConfig_Serialize, ModelKind } from "../ipc/bindings";
  import { openWindow } from "../lib/windows";
  import { openPath } from "@tauri-apps/plugin-opener";
  import { t, setLang as setI18nLang, wireLangEvents } from "../lib/i18n.svelte";
  import { ACCENTS, theme, setAccent, setMode } from "../lib/theme.svelte";
  import { cn } from "$lib/utils";
  import Button from "../ui/Button.svelte";
  import Icon from "../ui/Icon.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import Field from "../ui/Field.svelte";
  import Select from "../ui/Select.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Badge from "../ui/Badge.svelte";
  import Sheet from "../ui/Sheet.svelte";
  import ConfirmDialog from "../ui/ConfirmDialog.svelte";
  import Stepper from "../ui/Stepper.svelte";

  let providers: Provider_Serialize[] = $state([]);
  let models: ModelConfig_Serialize[] = $state([]);
  let languageMode = $state("system");
  let notificationsEnabled = $state(true);
  let maxConcurrent = $state(3);
  let parallelLimit = $state(3);
  let followNode = $state(true);
  let summaryModelId: string | null = $state(null);
  let imageModelId: string | null = $state(null);
  let fontCount = $state(0);
  let llmIdle = $state(180);
  let modeKey = $state("P");
  let modeMods: string[] = $state(["cmd", "shift"]);
  let modeDisabled = $state(false);
  let recordingShortcut = $state(false);
  let searchResultCount = $state(5);
  let searchTriggerMode = $state("auto");
  let searchKind = $state("none");
  let searxngUrl = $state("");
  let customUrl = $state("");
  let fetchBody = $state(false);
  let tavilyKey = $state("");
  let firecrawlKey = $state("");
  let hasTavily = $state(false);
  let hasFirecrawl = $state(false);
  let allowWrite = $state(true);
  let allowShell = $state(false);
  let recentPaths: string[] = $state([]);

  let skills: any[] = $state([]);
  let skillOn: Record<string, boolean> = $state({});
  let skillEnabled = $state(false);
  let skillAllowScripts = $state(false);
  let skillUserDir = $state("");

  let pendingDeleteProvider: Provider_Serialize | null = $state(null);
  let pendingDeleteModel: ModelConfig_Serialize | null = $state(null);

  let testQuery = $state("hello world");
  let testResults: { title: string; url: string; snippet: string }[] = $state([]);
  let testError = $state("");
  let isTesting = $state(false);

  let providerSheet = $state(false);
  let editingProvider: Provider_Serialize | null = $state(null);
  let pName = $state("");
  let pBase = $state("");
  let pKey = $state("");
  let showKey = $state(false);

  let modelSheet = $state(false);
  let editingModel: ModelConfig_Serialize | null = $state(null);
  let mDisplay = $state("");
  let mProvider = $state("");
  let mModelId = $state("");
  let mKind: ModelKind = $state("chat");
  let mTools = $state(true);
  let mPrompt = $state("");
  let mTemp = $state("");
  let mTopP = $state("");
  let mMaxTokens = $state("");
  let mMaxCtx = $state("8000");
  let mVision = $state(false);
  let mSize = $state("");

  const baseUrlValid = $derived.by(() => {
    const v = pBase.trim();
    if (!v) return false;
    try {
      const u = new URL(v);
      return !!u.protocol && !!u.host;
    } catch {
      return false;
    }
  });

  async function load() {
    providers = await commands.providerList();
    models = await commands.modelList();
    const s = await commands.settingsGet();
    languageMode = s.languageMode;
    notificationsEnabled = s.notificationsEnabled;
    maxConcurrent = s.maxConcurrentWorkflows;
    parallelLimit = s.toolsParallelLimit;
    followNode = s.workflowFollowRunning;
    imageModelId = s.imageModelId;
    llmIdle = s.llmIdleTimeoutSecs ?? 180;
    try {
      fontCount = await commands.fontCount();
    } catch {
      /* ignore */
    }
    modeKey = (s.workspaceModeShortcutKey || "p").toUpperCase();
    modeMods = s.workspaceModeShortcutMods ?? ["cmd", "shift"];
    modeDisabled = s.workspaceModeShortcutDisabled;
    setI18nLang(s.languageEnglish);
    summaryModelId = s.summaryModelId;
    searchResultCount = s.searchResultCount;
    searchTriggerMode = s.searchTriggerMode;
    const sc = await commands.searchConfigGet();
    searchKind = sc.providerKind;
    searxngUrl = sc.searxngBaseUrl;
    customUrl = sc.customUrlTemplate;
    searchResultCount = sc.resultCount;
    searchTriggerMode = sc.triggerMode;
    fetchBody = sc.fetchBody;
    hasTavily = sc.hasTavilyKey;
    hasFirecrawl = sc.hasFirecrawlKey;
    const ws = await commands.workspaceGet();
    allowWrite = ws.allowWrite;
    allowShell = ws.allowShell;
    recentPaths = ws.recentPaths;
    const ss = await commands.skillState();
    skills = ss.skills;
    skillOn = ss.on;
    skillEnabled = ss.enabled;
    skillAllowScripts = ss.allowScripts;
    skillUserDir = ss.userDir;
  }
  onMount(() => {
    void wireLangEvents();
    void load();
  });

  async function setLangMode(mode: string) {
    languageMode = mode;
    await commands.settingsSetLanguageMode(mode);
    const s = await commands.settingsGet();
    setI18nLang(s.languageEnglish);
  }
  async function setNotifications(v: boolean) {
    notificationsEnabled = v;
    await commands.settingsSetNotifications(v);
  }
  async function setMaxConcurrent(v: number) {
    maxConcurrent = Math.min(20, Math.max(1, v));
    await commands.settingsSetMaxConcurrent(maxConcurrent);
  }
  async function setSkillEnabled(v: boolean) {
    skillEnabled = v;
    await commands.skillSetEnabled(v);
  }
  async function setSkillOn(id: string, v: boolean) {
    await commands.skillSetOn(id, v);
    const ss = await commands.skillState();
    skillOn = ss.on;
  }
  async function setAllowScripts(v: boolean) {
    skillAllowScripts = v;
    await commands.skillSetAllowScripts(v);
  }
  async function openSkillsFolder() {
    if (skillUserDir) await openPath(skillUserDir);
  }
  function openAbout() {
    openWindow("about");
  }
  async function openLogsFolder() {
    const dir = await commands.logDir();
    if (dir) await openPath(dir);
  }
  async function exportLogs() {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const target = await save({ defaultPath: "verba-diagnostics.log" });
    if (typeof target === "string") {
      try {
        await commands.logExport(target);
      } catch (e) {
        alert(String(e));
      }
    }
  }

  async function saveSearch() {
    await commands.searchConfigSet({
      providerKind: searchKind as never,
      triggerMode: searchTriggerMode as never,
      searxngBaseUrl: searxngUrl,
      customUrlTemplate: customUrl,
      resultCount: searchResultCount,
      fetchBody,
    });
  }
  async function setCount(v: number) {
    searchResultCount = Math.min(20, Math.max(1, v));
    await commands.settingsSetSearchResultCount(searchResultCount);
  }
  async function setTrigger(v: string) {
    searchTriggerMode = v;
    await saveSearch();
  }
  async function setKind(k: string) {
    searchKind = k;
    await saveSearch();
  }
  async function saveKey(kind: string, value: string) {
    await commands.searchConfigSetKey(kind, value);
    const sc = await commands.searchConfigGet();
    hasTavily = sc.hasTavilyKey;
    hasFirecrawl = sc.hasFirecrawlKey;
  }
  async function runTest() {
    testError = "";
    testResults = [];
    isTesting = true;
    try {
      testResults = await commands.searchQuery(testQuery.trim(), searchResultCount);
    } catch (e) {
      testError = String(e);
    }
    isTesting = false;
  }
  async function setWrite(v: boolean) {
    allowWrite = v;
    await commands.workspaceSetWrite(v);
  }
  async function setShell(v: boolean) {
    allowShell = v;
    await commands.workspaceSetShell(v);
  }

  function addProvider() {
    editingProvider = null;
    pName = pBase = pKey = "";
    showKey = false;
    providerSheet = true;
  }
  function editProvider(p: Provider_Serialize) {
    editingProvider = p;
    pName = p.name;
    pBase = p.baseURL;
    pKey = "";
    showKey = false;
    providerSheet = true;
  }
  async function saveProvider() {
    if (editingProvider) {
      await commands.providerUpdate({ ...editingProvider, name: pName.trim(), baseURL: pBase.trim() }, pKey ? pKey : null);
    } else {
      await commands.providerAdd(pName.trim(), pBase.trim(), pKey);
    }
    providerSheet = false;
    await load();
  }
  async function confirmDeleteProvider() {
    const p = pendingDeleteProvider;
    pendingDeleteProvider = null;
    if (p) {
      await commands.providerDelete(p.id);
      await load();
    }
  }

  function addModel(providerId?: string) {
    editingModel = null;
    mDisplay = mModelId = mPrompt = mTemp = mTopP = mMaxTokens = "";
    mKind = "chat";
    mTools = true;
    mMaxCtx = "8000";
    mVision = false;
    mSize = "";
    mProvider = providerId ?? providers[0]?.id ?? "";
    modelSheet = true;
  }
  function editModel(m: ModelConfig_Serialize) {
    editingModel = m;
    mDisplay = m.displayName;
    mProvider = m.providerID;
    mModelId = m.modelID;
    mKind = m.kind;
    mTools = m.supportsTools;
    mPrompt = m.systemPrompt;
    mTemp = m.temperature?.toString() ?? "";
    mTopP = m.topP?.toString() ?? "";
    mMaxTokens = m.maxTokens?.toString() ?? "";
    mMaxCtx = String(m.maxContextCharacters);
    mVision = m.supportsVision ?? false;
    mSize = m.imageSize ?? "";
    modelSheet = true;
  }
  function num(s: string): number | null {
    const v = s.trim();
    if (!v) return null;
    const n = Number(v);
    return isNaN(n) ? null : n;
  }
  async function saveModel() {
    const existing = editingModel;
    await commands.modelUpsert({
      id: existing?.id ?? crypto.randomUUID(),
      displayName: mDisplay.trim(),
      providerID: mProvider,
      modelID: mModelId.trim(),
      kind: mKind,
      supportsTools: mTools,
      createdAt: existing?.createdAt ?? new Date().toISOString(),
      systemPrompt: mPrompt.trim(),
      temperature: num(mTemp),
      topP: num(mTopP),
      maxTokens: num(mMaxTokens),
      maxContextCharacters: Math.max(Number(mMaxCtx) || 8000, 1),
      settingsInitialized: true,
      supportsVision: mVision,
      imageSize: mSize.trim() || null,
    });
    modelSheet = false;
    await load();
  }
  async function confirmDeleteModel() {
    const m = pendingDeleteModel;
    pendingDeleteModel = null;
    if (m) {
      await commands.modelDelete(m.id);
      await load();
    }
  }
  async function setSummary(id: string) {
    summaryModelId = id || null;
    await commands.settingsSetSummaryModel(summaryModelId);
  }
  async function setImageModel(id: string) {
    imageModelId = id || null;
    await commands.settingsSetImageModel(imageModelId);
  }
  async function setParallel(v: number) {
    parallelLimit = Math.min(8, Math.max(1, v));
    await commands.settingsSetParallelLimit(parallelLimit);
  }
  async function setLlmIdle(v: number) {
    llmIdle = Math.min(1800, Math.max(30, v));
    await commands.settingsSetLlmIdleTimeout(llmIdle);
  }
  async function setFollow(v: boolean) {
    followNode = v;
    localStorage.setItem("wf.follow", v ? "1" : "0");
    await commands.settingsSetWorkflowFollow(v);
  }
  async function setModeShortcut() {
    await commands.settingsSetModeShortcut(modeKey.toLowerCase(), modeMods, modeDisabled);
  }

  const chatModels = $derived(models.filter((m) => m.kind === "chat"));
  const imageModels = $derived(models.filter((m) => m.kind === "image"));
  function modelsFor(pid: string) {
    return models.filter((m) => m.providerID === pid);
  }
  function kindLabel(k: ModelKind) {
    return k === "chat" ? t("对话") : k === "image" ? t("图片") : t("向量");
  }
  function kindColor(k: ModelKind) {
    return k === "chat" ? "var(--primary)" : k === "image" ? "var(--kind-image)" : "var(--kind-embedding)";
  }
  const rowCls = "flex min-h-[40px] items-center justify-between gap-2 border-b border-border px-3.5 text-[13px] last:border-b-0";
  const inlineCls = "h-8 rounded-md border border-input bg-background px-2 text-[12px] outline-none focus-visible:ring-2 focus-visible:ring-ring/35";
  const ACCENT_HEX: Record<string, string> = {
    blue: "#0a84ff",
    indigo: "#6366f1",
    violet: "#8b5cf6",
    emerald: "#10b981",
    rose: "#f43f5e",
    orange: "#f97316",
  };
</script>

<div class="h-full overflow-y-auto bg-muted">
    <div class="mx-auto flex max-w-[620px] flex-col gap-6 p-6 pb-14">
    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("语言")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        <div class={rowCls}>
          <span>{t("显示语言")}</span>
          <div class="inline-flex rounded-md bg-foreground/[0.06] p-0.5">
            <button class={cn("rounded px-3 py-1 text-[12px]", languageMode === "system" && "bg-background shadow-sm")} onclick={() => setLangMode("system")}>{t("跟随系统")}</button>
            <button class={cn("rounded px-3 py-1 text-[12px]", languageMode === "zh" && "bg-background shadow-sm")} onclick={() => setLangMode("zh")}>中文</button>
            <button class={cn("rounded px-3 py-1 text-[12px]", languageMode === "en" && "bg-background shadow-sm")} onclick={() => setLangMode("en")}>English</button>
          </div>
        </div>
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("外观")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        <div class={rowCls}>
          <span>{t("显示模式")}</span>
          <div class="inline-flex rounded-md bg-foreground/[0.06] p-0.5">
            <button class={cn("rounded px-3 py-1 text-[12px]", theme.mode === "system" && "bg-background shadow-sm")} onclick={() => setMode("system")}>{t("跟随系统")}</button>
            <button class={cn("rounded px-3 py-1 text-[12px]", theme.mode === "light" && "bg-background shadow-sm")} onclick={() => setMode("light")}>{t("浅色")}</button>
            <button class={cn("rounded px-3 py-1 text-[12px]", theme.mode === "dark" && "bg-background shadow-sm")} onclick={() => setMode("dark")}>{t("深色")}</button>
          </div>
        </div>
        <div class={rowCls}>
          <span>{t("主题色")}</span>
          <div class="flex gap-2">
            {#each ACCENTS as a (a)}
              <button
                class={cn("size-5 rounded-full ring-offset-2 ring-offset-card transition-shadow", theme.accent === a && "ring-2 ring-foreground/40")}
                style="background:{ACCENT_HEX[a]}"
                title={a}
                onclick={() => setAccent(a)}
              ></button>
            {/each}
          </div>
        </div>
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("联网搜索")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        <div class={rowCls}>
          <span>{t("搜索服务商")}</span>
          <select class={inlineCls} value={searchKind} onchange={(e: Event) => setKind((e.target as HTMLSelectElement).value)}>
            <option value="none">{t("不启用")}</option>
            <option value="bundled">{t("内置搜索（本地）")}</option>
            <option value="firecrawl">Firecrawl</option>
            <option value="duckduckgo">DuckDuckGo</option>
            <option value="tavily">Tavily</option>
            <option value="searxng">{t("SearXNG（自建）")}</option>
            <option value="custom">{t("自定义接口")}</option>
          </select>
        </div>
        {#if searchKind === "tavily"}
          <div class={rowCls}>
            <input class={cn(inlineCls, "flex-1")} type="password" bind:value={tavilyKey} placeholder={hasTavily ? "••••••" : "Tavily API Key"} />
            <Button onclick={() => saveKey("tavily", tavilyKey)}>{t("保存")}</Button>
          </div>
        {:else if searchKind === "firecrawl"}
          <div class={rowCls}>
            <input class={cn(inlineCls, "flex-1")} type="password" bind:value={firecrawlKey} placeholder={hasFirecrawl ? "••••••" : "Firecrawl API Key"} />
            <Button onclick={() => saveKey("firecrawl", firecrawlKey)}>{t("保存")}</Button>
          </div>
        {:else if searchKind === "searxng"}
          <div class={rowCls}>
            <input class={cn(inlineCls, "flex-1")} bind:value={searxngUrl} placeholder="https://searx.example.com" />
            <Button onclick={saveSearch}>{t("保存")}</Button>
          </div>
        {:else if searchKind === "custom"}
          <div class={rowCls}>
            <input class={cn(inlineCls, "flex-1")} bind:value={customUrl} placeholder={"http://127.0.0.1:53102/search?q={query}&limit={count}"} />
            <Button onclick={saveSearch}>{t("保存")}</Button>
          </div>
        {/if}
        <div class={rowCls}>
          <span>{t("结果条数")}</span>
          <Stepper value={searchResultCount} min={1} max={20} onchange={setCount} />
        </div>
        {#if searchKind !== "bundled" && searchKind !== "none"}
          <div class={rowCls}>
            <span>{t("对搜索结果做正文抓取")}</span>
            <Toggle checked={fetchBody} onchange={(v) => { fetchBody = v; saveSearch(); }} />
          </div>
        {/if}
        <div class={rowCls}>
          <span>{t("搜索触发方式")}</span>
          <select class={inlineCls} value={searchTriggerMode} onchange={(e: Event) => setTrigger((e.target as HTMLSelectElement).value)}>
            <option value="auto">{t("自动（模型按需搜索）")}</option>
            <option value="always">{t("每题必搜")}</option>
          </select>
        </div>
        <div class={rowCls}>
          <input class={cn(inlineCls, "flex-1")} bind:value={testQuery} placeholder={t("测试关键词")} />
          <Button onclick={runTest} disabled={isTesting || !testQuery.trim() || searchKind === "none"}>{t("测试")}</Button>
        </div>
        {#if isTesting}<div class="px-3.5 text-[11px] text-muted-foreground">{t("搜索中")}…</div>{/if}
        {#if testError}<div class="px-3.5 text-[11px] text-destructive">{testError}</div>{/if}
        {#each testResults as r (r.url)}
          <div class="truncate px-3.5 text-[11px] text-muted-foreground">{r.title} — {r.url}</div>
        {/each}
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("工具")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        <div class={rowCls}>
          <span class="text-[11px] text-muted-foreground">{t("工具管理说明")}</span>
          <Button onclick={() => openWindow("manager", { tab: "tools" })}>{t("打开工具管理")}</Button>
        </div>
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("技能")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        <div class={rowCls}><span>{t("启用智能体技能")}</span><Toggle checked={skillEnabled} onchange={setSkillEnabled} /></div>
        {#if skillEnabled}
          {#each skills as s (s.id)}
            <div class={rowCls}><span>{s.name}</span><Toggle checked={skillOn[s.id] !== false} onchange={(v) => setSkillOn(s.id, v)} /></div>
          {/each}
          {#if skills.length === 0}<div class="px-3.5 py-2 text-[11px] text-muted-foreground">{t("暂无技能")}</div>{/if}
          <div class={cn(rowCls, "justify-start")}><Button onclick={openSkillsFolder}>{t("打开技能目录")}</Button></div>
          <div class={rowCls}><span>{t("允许运行技能脚本")}</span><Toggle checked={skillAllowScripts} onchange={setAllowScripts} /></div>
        {/if}
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("工作区设置")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        <div class={rowCls}><span>{t("允许文件写入（逐次仍需确认）")}</span><Toggle checked={allowWrite} onchange={setWrite} /></div>
        <div class={rowCls}><span>{t("允许运行命令（逐次仍需确认）")}</span><Toggle checked={allowShell} onchange={setShell} /></div>
        {#if recentPaths.length}
          <div class="px-3.5 pt-2 text-[11px] text-muted-foreground">{t("最近使用的工作区")}</div>
          {#each recentPaths as p (p)}<div class="truncate px-3.5 text-[11px] text-muted-foreground">{p}</div>{/each}
        {/if}
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("通知与工作流")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        <div class={rowCls}><span>{t("启用系统通知")}</span><Toggle checked={notificationsEnabled} onchange={setNotifications} /></div>
        <div class={rowCls}>
          <span>{t("工作流并发上限")}</span>
          <Stepper value={maxConcurrent} min={1} max={20} onchange={setMaxConcurrent} />
        </div>
        <div class={rowCls}>
          <span>{t("并行工具上限（生成图片 / 并行迭代）")}</span>
          <Stepper value={parallelLimit} min={1} max={8} onchange={setParallel} />
        </div>
        <div class={rowCls}>
          <span>{t("请求超时（秒，长时间无响应则中止）")}</span>
          <input class={inlineCls} type="number" value={llmIdle} min="30" max="1800" onchange={(e: Event) => setLlmIdle(Number((e.target as HTMLInputElement).value) || 180)} />
        </div>
        <div class={rowCls}><span>{t("运行视图跟随当前节点")}</span><Toggle checked={followNode} onchange={setFollow} /></div>
        <div class={rowCls}>
          <span>{t("字体")}</span>
          <div class="flex items-center gap-2">
            <span class="text-[12px] text-muted-foreground">{fontCount}</span>
            <Button size="sm" onclick={async () => { await commands.fontClear(); fontCount = await commands.fontCount(); }}>{t("清空")}</Button>
          </div>
        </div>
        <div class={rowCls}>
          <span>{t("计划/工作模式快捷键")}</span>
          <div class="flex items-center gap-2">
            <button class={inlineCls}
              onclick={() => (recordingShortcut = true)}
              onkeydown={(e) => {
                if (!recordingShortcut) return;
                e.preventDefault();
                const k = e.key;
                if (k === "Escape") { recordingShortcut = false; return; }
                if (["Shift", "Control", "Alt", "Meta"].includes(k)) return;
                const mods: string[] = [];
                if (e.metaKey) mods.push("cmd");
                if (e.ctrlKey) mods.push("ctrl");
                if (e.altKey) mods.push("alt");
                if (e.shiftKey) mods.push("shift");
                modeMods = mods;
                modeKey = k.length === 1 ? k.toUpperCase() : k;
                recordingShortcut = false;
                void setModeShortcut();
              }}
              tabindex="0">
              {recordingShortcut ? t("按下快捷键…") : (modeDisabled ? t("已禁用") : `${modeMods.join("+")}+${modeKey}`)}
            </button>
            <Toggle checked={!modeDisabled} onchange={(v) => { modeDisabled = !v; void setModeShortcut(); }} />
          </div>
        </div>
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("关于与诊断")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        <div class={cn(rowCls, "justify-start")}><Button onclick={openAbout}>{t("关于 Verba")}</Button></div>
        <div class={cn(rowCls, "justify-start")}><Button onclick={openLogsFolder}>{t("打开日志文件夹")}</Button><Button onclick={exportLogs}>{t("导出诊断日志")}</Button></div>
        {#if skillUserDir}<div class={cn(rowCls, "justify-start")}><Button onclick={openSkillsFolder}>{t("打开技能目录")}</Button></div>{/if}
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("服务商")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        {#if providers.length === 0}<div class="px-3.5 py-2 text-[11px] text-muted-foreground">{t("还没有配置任何服务商")}</div>{/if}
        {#each providers as p (p.id)}
          <div class="group flex items-center gap-2.5 border-b border-border px-3.5 py-2 last:border-b-0 hover:bg-accent">
            <div class="flex min-w-0 flex-1 flex-col gap-px">
              <div>{p.name}</div>
              <div class="truncate text-[11px] text-muted-foreground">{p.baseURL}</div>
            </div>
            <div class="flex gap-1 opacity-0 transition-opacity group-hover:opacity-100">
              <IconButton name="pencil" size={14} title={t("编辑")} onclick={() => editProvider(p)} />
              <IconButton name="trash" size={14} title={t("删除")} danger onclick={() => (pendingDeleteProvider = p)} />
            </div>
          </div>
        {/each}
        <div class="px-3.5 py-2"><Button onclick={addProvider}><Icon name="plus" size={14} /> {t("添加服务商")}</Button></div>
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="px-1 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase">{t("模型")}</h2>
      <div class="flex flex-col overflow-hidden rounded-xl border border-border bg-card shadow-sm">
        {#if models.length === 0}<div class="px-3.5 py-2 text-[11px] text-muted-foreground">{t("还没有配置任何模型")}</div>{/if}
        {#each providers as p (p.id)}
          {#if modelsFor(p.id).length}
            <div class="px-3.5 pt-2 pb-0.5 text-[11px] font-semibold text-muted-foreground">{p.name}</div>
            {#each modelsFor(p.id) as m (m.id)}
              <div class="group flex items-center gap-2.5 border-b border-border px-3.5 py-2 last:border-b-0 hover:bg-accent">
                <Badge text={kindLabel(m.kind)} color={kindColor(m.kind)} />
                <div class="flex min-w-0 flex-1 flex-col gap-px">
                  <div>{m.displayName}</div>
                  <div class="truncate text-[11px] text-muted-foreground">{m.modelID}</div>
                </div>
                <div class="flex gap-1 opacity-0 transition-opacity group-hover:opacity-100">
                  <IconButton name="pencil" size={14} title={t("编辑")} onclick={() => editModel(m)} />
                  <IconButton name="trash" size={14} title={t("删除")} danger onclick={() => (pendingDeleteModel = m)} />
                </div>
              </div>
            {/each}
          {/if}
        {/each}
        <div class={rowCls}>
          <span>{t("摘要模型")}</span>
          <select class={inlineCls} value={summaryModelId ?? ""} onchange={(e: Event) => setSummary((e.target as HTMLSelectElement).value)}>
            <option value="">{t("无（跟随会话模型）")}</option>
            {#each chatModels as m (m.id)}<option value={m.id}>{m.displayName}</option>{/each}
          </select>
        </div>
        <div class={rowCls}>
          <span>{t("默认图片模型")}</span>
          <select class={inlineCls} value={imageModelId ?? ""} onchange={(e: Event) => setImageModel((e.target as HTMLSelectElement).value)}>
            <option value="">{t("未配置（不启用生成图片）")}</option>
            {#each imageModels as m (m.id)}<option value={m.id}>{m.displayName}</option>{/each}
          </select>
        </div>
        <div class="px-3.5 py-2"><Button onclick={() => addModel()}><Icon name="plus" size={14} /> {t("添加模型")}</Button></div>
      </div>
    </section>
  </div>
</div>

<Sheet open={providerSheet} title={editingProvider ? t("编辑服务商") : t("添加服务商标题")} onClose={() => (providerSheet = false)}>
  <Field label={t("名称")} bind:value={pName} />
  <Field label="Base URL" bind:value={pBase} invalid={!baseUrlValid && pBase.length > 0}
    note={baseUrlValid || !pBase ? t("BaseUrlNote") : t("请输入合法的URL")} />
  <div class="flex items-end gap-1.5">
    <Field label="API Key" bind:value={pKey} type={showKey ? "text" : "password"} />
    <button class="p-1.5 text-muted-foreground hover:text-foreground" onclick={() => (showKey = !showKey)}><Icon name={showKey ? "eye.slash" : "eye"} size={15} /></button>
  </div>
  <div slot="footer" class="flex items-center gap-2">
    <Button onclick={() => (providerSheet = false)}>{t("取消")}</Button>
    <Button variant="primary" disabled={!pName.trim() || !baseUrlValid} onclick={saveProvider}>{t("保存")}</Button>
  </div>
</Sheet>

<Sheet open={modelSheet} title={editingModel ? t("编辑模型") : t("添加模型标题")} width={470} onClose={() => (modelSheet = false)}>
  <Field label={t("显示名称")} bind:value={mDisplay} />
  <Select label={t("服务商")} value={mProvider} options={providers.map((p) => ({ value: p.id, label: p.name }))} onchange={(v) => (mProvider = v)} />
  <Field label={t("模型ID")} bind:value={mModelId} placeholder="gpt-4o" />
  <div class="flex items-center justify-between gap-2.5 text-[13px]">
    <span>{t("类型")}</span>
    <div class="inline-flex rounded-md bg-foreground/[0.06] p-0.5">
      <button class={cn("rounded px-3 py-1 text-[12px]", mKind === "chat" && "bg-background shadow-sm")} onclick={() => (mKind = "chat")}>{t("对话")}</button>
      <button class={cn("rounded px-3 py-1 text-[12px]", mKind === "image" && "bg-background shadow-sm")} onclick={() => (mKind = "image")}>{t("图片")}</button>
      <button class={cn("rounded px-3 py-1 text-[12px]", mKind === "embedding" && "bg-background shadow-sm")} onclick={() => (mKind = "embedding")}>{t("向量")}</button>
    </div>
  </div>
  <div class="flex items-center justify-between gap-2.5 text-[13px]"><span>{t("支持工具调用")}</span><Toggle checked={mTools} onchange={(v) => (mTools = v)} /></div>
  {#if mKind === "chat"}
    <Field label="Temperature" bind:value={mTemp} placeholder="留空使用服务端默认" />
    <Field label="Top P" bind:value={mTopP} placeholder="留空使用服务端默认" />
    <Field label="Max Tokens" bind:value={mMaxTokens} placeholder="留空使用服务端默认" />
    <Field label="最大上下文字符数" bind:value={mMaxCtx} type="number" />
    <div class="flex items-center justify-between gap-2.5 text-[13px]"><span>{t("支持图片输入（多模态）")}</span><Toggle checked={mVision} onchange={(v) => (mVision = v)} /></div>
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("系统提示词")}</span><textarea class="resize-y rounded-md border border-input bg-background p-2 text-[13px] text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring/35" bind:value={mPrompt} rows="3"></textarea></label>
  {:else if mKind === "image"}
    <label class="flex flex-col gap-1 text-xs text-muted-foreground"><span>{t("默认尺寸（如 1024x1024）")}</span>
      <select class={inlineCls} value={mSize} onchange={(e) => (mSize = (e.currentTarget as HTMLSelectElement).value)}>
        <option value="">{t("默认（1024x1024）")}</option>
        {#each ["1024x1024","1200x800","800x1200","1152x864","864x1152","1344x768","768x1344","1792x1024","1024x1792"] as sz (sz)}
          <option value={sz}>{sz}</option>
        {/each}
      </select>
    </label>
  {/if}
  <div slot="footer" class="flex items-center gap-2">
    <Button onclick={() => (modelSheet = false)}>{t("取消")}</Button>
    <Button variant="primary" disabled={!mDisplay.trim() || !mModelId.trim() || !mProvider} onclick={saveModel}>{t("保存")}</Button>
  </div>
</Sheet>

<ConfirmDialog open={pendingDeleteProvider !== null} title={t("删除服务商？")}
  message={t("将同时删除该服务商下的所有模型，并影响正在使用它们的会话。此操作无法撤销。")}
  confirmText={t("删除")} cancelText={t("取消")} destructive onConfirm={confirmDeleteProvider} onCancel={() => (pendingDeleteProvider = null)} />
<ConfirmDialog open={pendingDeleteModel !== null} title={t("删除模型？")}
  message={t("将影响正在使用该模型的会话。此操作无法撤销。")}
  confirmText={t("删除")} cancelText={t("取消")} destructive onConfirm={confirmDeleteModel} onCancel={() => (pendingDeleteModel = null)} />
