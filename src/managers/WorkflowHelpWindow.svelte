<script lang="ts">
  import { t } from "../lib/i18n.svelte";
</script>

<div class="h-full overflow-y-auto bg-background">
  <div class="flex max-w-[760px] flex-col gap-4.5 px-6 py-6">
    <h1 class="text-[18px] font-bold">{t("工作流填写帮助")}</h1>

    <section class="flex flex-col gap-2">
      <h2 class="text-[14px] font-semibold">{t("可用变量（{{...}}）")}</h2>
      <ul class="flex flex-col gap-1 text-[13px] text-muted-foreground">
        <li>{t("• {{input.键}} 或 {{键}}：开始节点里定义的输入。")}</li>
        <li>{t("• {{输出变量}}：某节点检查器里填的「输出变量」。其它节点用它引用该节点结果。")}</li>
        <li>{t("• 迭代节点内：{{item}}（或自定义项变量名）、{{index}}（从 1 开始）。")}</li>
        <li>{t("• 变量名只允许 A-Za-z0-9_.-（不支持中文/空格）。")}</li>
        <li>{t("• 注意：不支持 {{prev}}；要引用上一步输出，请给上一步设「输出变量」再用 {{那个变量}}。")}</li>
      </ul>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="text-[14px] font-semibold">{t("各节点怎么填")}</h2>
      <div class="flex flex-col gap-1 text-[13px] text-muted-foreground">
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("开始")}</span><span>{t("输入参数（键/标签/类型/必填/默认）；键就是 {{键}}。")}</span></div>
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("模型")}</span><span>{t("提示词（可含变量）。")}</span></div>
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("智能体")}</span><span>{t("提示词 + 绑定智能体 +（可选）限定工具/技能。")}</span></div>
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("工具")}</span><span>{t("选择工具 → 自动填 JSON 参数；按「参数字段」逐个填，或切到「直接编辑 JSON」。")}</span></div>
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("知识库")}</span><span>{t("检索内容（变量）。")}</span></div>
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("转换")}</span><span>{t("模板：纯文本拼接变量。")}</span></div>
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("聚合")}</span><span>{t("把上游各节点输出合并为一段文本。")}</span></div>
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("条件")}</span><span>{t("表达式：A contains B / A == B / A != B / 真值；可用 and / or（或“且/或”）组合；底部「是/否」两个出口分别连线。")}</span></div>
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("人工确认")}</span><span>{t("确认提示；确认与否会影响走向，运行记录里可见。")}</span></div>
        <div class="flex gap-2"><span class="w-[76px] flex-none font-semibold text-foreground">{t("逐项执行")}</span><span>{t("任意可执行节点可开「对列表逐项执行」：填列表表达式 + 项变量名。")}</span></div>
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="text-[14px] font-semibold">{t("工具参数（JSON）")}</h2>
      <ul class="flex flex-col gap-1 text-[13px] text-muted-foreground">
        <li>{t("• 工具节点的参数是 JSON，字符串值里可直接写 {{变量}}（多行/引号安全）。")}</li>
        <li>{t("• 选择工具后会自动填一份参数骨架；「参数字段」列出每个字段的类型/是否必填/说明。")}</li>
        <li>{t("• 常见示例：")}</li>
      </ul>
      <pre class="rounded-md bg-muted p-2 text-[12px]">{"{\"path\": \"{{input.path}}\"}"}</pre>
      <pre class="rounded-md bg-muted p-2 text-[12px]">{"{\"query\": \"{{input.topic}}\"}"}</pre>
      <pre class="rounded-md bg-muted p-2 text-[12px]">{"{\"content\": \"{{final}}\", \"filename\": \"{{input.topic}}-报告.md\"}"}</pre>
      <p class="text-[13px] text-muted-foreground">{t("• 自定义工具 / MCP 工具：按其参数定义同理（自定义工具在「工具管理」里能看到你建的字段）。")}</p>
    </section>

    <section class="flex flex-col gap-2">
      <h2 class="text-[14px] font-semibold">{t("删除与编辑")}</h2>
      <ul class="flex flex-col gap-1 text-[13px] text-muted-foreground">
        <li>{t("• 删除连线：把鼠标移到线上，点中点的「×」；或选中线按 Delete。")}</li>
        <li>{t("• 删除节点：选中节点按 Delete。")}</li>
      </ul>
    </section>
  </div>
</div>
