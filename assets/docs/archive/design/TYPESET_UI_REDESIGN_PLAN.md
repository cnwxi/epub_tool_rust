# 书籍简排页面菜单层级与视觉升级方案

- 执行对象：GPT 6.3 Astra High
- 性质：设计方案，仅描述要改什么、改成什么样、如何验收；本文件不含代码实现
- 基线：当前分支 `fix/typeset-menu-hierarchy` 的工作区状态。工作区已有未提交改动（`TypesetSection.vue` 新增，`TypesetPanel.vue` / `TypesetBookPanel.vue` / `TypesetChapterPreview.vue` / `AppIcon.vue` / `style.css` 已修改）；执行时请先 `git status` / `git diff`，在现有改动上继续，**不要 reset 或 checkout**。

## 1. 现状问题

针对当前实现（不是 `HEAD`）：

1. **折叠菜单层级不明确**
   - 顶层与嵌套层都依赖同一套 `<details>/<summary>` 通用选择器（`details[open] > summary`、`summary:hover` 等），导致嵌套层在交互和层级感上看起来只是“缩小版的一级菜单”。
   - 当前把 `自定义 CSS`、`文字规则`、`脚注样式`、`裁切与尺寸`，以及书籍面板的 `广告规则` 都做成了嵌套 `<details>`，产生大量外观相同的二级折叠项，页面显得碎且乱。
   - 打开一个功能项后，内容直接铺在灰底块里，缺少“标题行 → 内容区 → 子项 → 条目卡”的明确容器与缩进变化。

2. **展开后出现矩形选中块**
   - `.typeset-section[open]` 给整个打开区域加了 `--surface-muted` 背景和 `inset 0 0 0 1px var(--border-subtle)` 内描边，展开后的功能项像被选中/聚焦的矩形按钮。
   - `details[open] > summary` 和 `summary:active` 还会把文字切成 `--accent-dark`，展开状态同时出现底色、描边、文字变色、图标实底，视觉噪音过多。
   - 图标在打开时从 `--accent-soft` 变成实底 `--accent`，进一步强化“被选中”的错觉。

3. **整页与其他页面存在设计差距**
   - 「批量设置」「单本编辑」只有 `h2` + 行内说明，缺少设置页/关于页使用的 `eyebrow + h2 + 说明` 标题结构和统一的内部卡片语言。
   - 字段、分组、条目卡之间间距和表面角色不统一：既有 `settings-stack`、`.item.font-advanced-options`、`font-advanced-options`，也有裸字段直接堆叠。
   - 当前书目标识仍是一行简单文字，没有成为一个独立的“当前编辑对象”信息条。

## 2. 设计目标

必须同时满足：

1. 一眼区分 **功能分组（L1）→ 折叠子分组（L2）→ 静态字段组 / 条目卡（L3）**，且最多只有两层可折叠菜单。
2. 彻底取消展开后的矩形选中块：展开只通过内容区出现、箭头旋转和轻量图标反馈表达；不得用整块背景、内描边或整行强调色模拟“选中”。
3. 页面视觉对齐设置页/关于页：沿用 `--surface-*`、`--border-subtle`、`--layout-*` 等现有 token，不新增色值、字体或装饰性阴影。
4. 保留所有现有行为、绑定、禁用态、`open` / `@toggle` 逻辑和无障碍语义，不改任何 Rust / 协议 / 任务逻辑。

## 3. 信息架构

### 3.1 视觉角色与层级（只有 L1、L2 可折叠）

| 角色 | 用法 | 示例 | 是否可折叠 | 视觉标识 |
| --- | --- | --- | --- | --- |
| 页面分组标题 | 面板内模块分组 | 排版与字体、图片与目录、压缩与体积；书籍资料、章节处理、本机记录 | 否 | 11px / 650、次级文字色、字距 0.08em、无图标无箭头 |
| L1 功能项 | 顶层功能菜单 | 简排预设、阅读版式与 CSS、字体、文字规则与脚注、封面与插图、章节编辑与预览等 | 是 | 白色圆角卡片 + 1px 细边框；52px 高；32px 图标块；右侧摘要值 + 箭头 |
| L2 折叠子分组 | 仅用于长/次要的可折叠内容 | `文字规则`、`广告规则` | 是 | 无卡片、无图标；左侧箭头；13px 标题；内容缩进 + 左侧 2px 竖线 |
| 静态字段组 | 内容区内的固定小节 | 页面与行距、章标题与首字、自定义 CSS、脚注样式、裁切与尺寸、查找与替换 | 否 | 13px / 600 黑色小标题 + 分隔线，无箭头、无 hover 交互 |
| L3 条目卡 | 重复出现的可编辑条目 | 文字规则卡、插图卡、广告规则卡、草稿条目 | 否 | 灰底内容区上的白色卡片；1px 边框；10px 圆角；14px 内边距；标题 + 右侧操作 |

**硬性规则：**

- 可折叠菜单最多 2 层（L1、L2）。禁止出现第三层 `<details>`。
- 静态字段组和 L3 条目卡**不得**使用 `<details>`、箭头、展开/收起交互或图标块，避免和菜单混淆。
- L2 只保留以下两处：`字体、文字规则与脚注` 内的 `文字规则`；`全文替换与广告清理` 内的 `广告规则`。
- 其他当前嵌套项全部降级为静态字段组：`自定义 CSS`、`脚注样式`、`裁切与尺寸` 不再折叠。

### 3.2 页面分组

**批量设置（TypesetPanel.vue）**

| 分组标题 | L1 功能项（按顺序） |
| --- | --- |
| 排版与字体 | 简排预设；阅读版式与 CSS；字体、文字规则与脚注 |
| 图片与目录 | 图片布局与尺寸；独立目录页 |
| 压缩与体积 | 图片与字体压缩 |

**单本编辑（TypesetBookPanel.vue）**

| 分组标题 | L1 功能项（按顺序） |
| --- | --- |
| 书籍资料 | 封面与插图；书籍信息与简介；书前与书后说明 |
| 章节处理 | 章节编辑与预览；章节整理；全文替换与广告清理 |
| 本机记录 | 本机草稿（仅当 `drafts.state.paths.length` 存在时显示） |

分组容器使用 `<div class="typeset-menu-group">`，内部先放 `<p class="typeset-menu-label">…</p>`，再放 `<div class="typeset-menu-list">` 包裹该组 L1 `TypesetSection`。条件性内容要保证空组不渲染（例如书籍未读取时只渲染有内容的组）。

### 3.3 现有嵌套项处理表

| 现有折叠子项 | 所在 L1 | 处理结果 |
| --- | --- | --- |
| 自定义 CSS | 阅读版式与 CSS | 改为静态字段组，标题右侧可保留 `已追加 / 未追加` 的 `.group-meta` 小字 |
| 文字规则 | 字体、文字规则与脚注 | 保留为 L2 折叠子分组，显示 `N 条` |
| 脚注样式 | 字体、文字规则与脚注 | 改为静态字段组 |
| 裁切与尺寸 | 图片布局与尺寸 | 改为静态字段组 |
| 广告规则 | 全文替换与广告清理 | 保留为 L2 折叠子分组，显示 `N 条` |

## 4. 视觉规范

所有颜色使用 `frontend/src/theme.css` 现有 token；浅色/深色模式只靠 token 自动适配，不写死色值。

### 4.1 表面层级

按“外到内”的表面关系设计：

1. **面板**：沿用 `.panel`：`--surface-panel`、14px 圆角、1px `--border-subtle`、18px 内边距。
2. **L1 卡片**：白底 `--surface-panel`，1px `--border-subtle`，10px 圆角，无投影；卡片之间 8px 间距。
3. **L1 内容区**：`--surface-muted`，仅内容区铺底；上边 1px 分隔线，底部圆角跟随卡片；内边距 16px。**标题行保持白底**。
4. **L2 子分组**：透明底，无边框卡片；顶部 1px 分隔线 + 缩进内容左侧 2px `--accent-border` 竖线。
5. **静态字段组**：透明底，13px 小标题；相邻字段组之间用 1px `--border-subtle` 分隔并留 14px 上间距。
6. **L3 条目卡**：灰底内容区上的白卡（`--surface-panel`），1px `--border-subtle`，10px 圆角，14px 内边距，卡片间 10–12px 间距。

### 4.2 L1 状态规则（重点）

| 状态 | 表现 |
| --- | --- |
| 默认 | 白底卡片；无阴影；标题 14px / 600 `--text-primary`；摘要值 12.5px 常规 `--text-secondary`；图标块 32×32、圆角 9px、`--surface-muted` 底 + `--accent-dark` 图标；右侧箭头 16px `--text-secondary` |
| 悬停 | 仅 summary 行背景 `--surface-hover`（不是整个卡片）；图标块背景 `--accent-soft`；不得位移、缩放或改布局 |
| 展开（open） | **不改变整个 `details` 的背景、边框、阴影**；summary 仍为白底；内容区以 `--surface-muted` 出现；图标块变为 `--accent-soft` 底 + `--accent-dark` 图标（**不要实底 `--accent`**）；箭头旋转到向下并变为 `--accent-dark` |
| 按下（active） | 仅 summary 背景 `--surface-hover`；**不要**切文字颜色、不要内描边、不要阴影 |
| 键盘焦点 | `:focus-visible` 显示 2px `--focus` 轮廓，`outline-offset: -2px`，圆角贴合 summary（8–9px）；鼠标点击不显示焦点框 |
| 禁用 | 沿用 `fieldset:disabled` 行为；不要用背景色模拟禁用 |

必须删除的旧样式：

- `.typeset-section[open] { background: var(--surface-muted); box-shadow: inset 0 0 0 1px var(--border-subtle); }` 整段删除。
- `details[open] > summary { color: var(--accent-dark) }` 及 `summary:active { color: var(--accent-dark) }` 删除。
- 不要让 `details[open] > summary` 同时命中 L1/L2；所有规则必须通过显式层级类限定。

### 4.3 L2 子分组样式

- 无卡片边框、无背景、无图标块；`border-top: 1px solid var(--border-subtle)`。
- summary：最小高度 44px，上下 8px 内边距；13px / 600 `--text-primary`；箭头放左侧（`order: -1` 或模板中前置），14px。
- 悬停：文字变 `--accent-dark`，**不加背景块**。
- 展开：箭头旋转并变 `--accent-dark`；内容区无底色，`margin-left: 7px; padding-left: 14px; border-left: 2px solid var(--accent-border)`，与父内容区同底 `--surface-muted` 透出。
- 摘要值 12px 常规 `--text-secondary`。
- 如果 L2 内没有内容，则不渲染父级或显示空提示；不改变现有可能条件。

### 4.4 字号与间距

- L1 标题 14px / 600；L2 标题 13px / 600；静态字段组标题 13px / 600；L3 标题 13.5px / 600。
- 分组标题 11px / 650，`letter-spacing: 0.08em`，`--text-secondary`。
- 字段标签沿现有 12.5px / 600 `--text-secondary`；输入框保持 38px 高、1px `--border-control`。
- 间距顺序：菜单组之间 12px；组标题与列表之间 6px；L1 卡片之间 8px；L1 内容区内部 14px；字段组内部 12px；L3 卡片内部 12px。

## 5. 组件与模板改造

### 5.1 `TypesetSection.vue`

- 将层级从“有无 `icon` 推断”改为显式 prop：`level?: 1 | 2`，默认 `1`；保留 `label`、`value`、`icon`。
- 根节点继续使用单个 `<details>`，保证 `open`、`@toggle` 等 fallthrough 属性和原生语义不丢。
- 模板建议结构：
  - L1：`summary` 内依次为 `.section-icon`（仅 L1 有）→ `.section-label` → `.section-value` → `.section-chevron`（右侧）。
  - L2：`summary` 内依次为 `.section-chevron`（左侧，14px）→ `.section-label` → `.section-value`，不渲染图标块。
  - `.section-body` 不再强制挂 `settings-stack`；由组件内部 `display: grid; gap` 控制间距，或显式保留 `.section-body` 样式。
- 所有 scoped 样式按 `.typeset-section--l1` / `.typeset-section--l2` 分开写；禁止再用裸 `details`、`summary`、`details[open]` 选择器批量命中两层。
- **不要给 `details` 或 `.typeset-card` 设置 `overflow: hidden`**：内容区里的 `SettingSelect` 下拉菜单是绝对定位的，会被裁切。需要裁切圆角时只给 `.section-body` 自身设置底部圆角。
- 保留 `summary:focus:not(:focus-visible) { outline: none }`，并在 `:focus-visible` 时使用 `outline-offset: -2px`。
- 窄容器查询 `@container (max-width: 340px)` 改为显式 grid areas：第一行 `icon label chevron`，第二行 `icon value chevron`；`value` 在窄屏下移到标题下方左对齐，字号 12px；禁止截断长标题。

参考 CSS 方向（执行时可按此落地，名称可保持同一套）：

```css
.typeset-section {
  min-width: 0;
  border: 1px solid var(--border-subtle);
  border-radius: var(--layout-radius-md);
  background: var(--surface-panel);
}

.typeset-section > summary {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 52px;
  padding: 10px 12px;
  border-radius: calc(var(--layout-radius-md) - 1px);
  color: var(--text-primary);
  font-size: 14px;
  font-weight: 600;
  list-style: none;
  cursor: pointer;
}

.typeset-section > summary::-webkit-details-marker { display: none; }

/* L1 */
.typeset-section--l1 > summary:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: -2px;
  border-radius: 8px;
}

.typeset-section--l1[open] > summary {
  border-radius: calc(var(--layout-radius-md) - 1px) calc(var(--layout-radius-md) - 1px) 0 0;
}

.typeset-section--l1[open] > summary .section-icon {
  background: var(--accent-soft);
  color: var(--accent-dark);
}

.typeset-section--l1 > .section-body {
  display: grid;
  gap: 14px;
  padding: var(--layout-pad-lg);
  border-top: 1px solid var(--border-subtle);
  border-radius: 0 0 calc(var(--layout-radius-md) - 1px) calc(var(--layout-radius-md) - 1px);
  background: var(--surface-muted);
}

/* L2 */
.typeset-section--l2 {
  border: 0;
  border-top: 1px solid var(--border-subtle);
  border-radius: 0;
  background: transparent;
}

.typeset-section--l2 > summary {
  min-height: 44px;
  padding: 8px 0;
  gap: 6px;
  border-radius: 6px;
  font-size: 13px;
  font-weight: 600;
}

.typeset-section--l2 > .section-body {
  display: grid;
  gap: 12px;
  margin-left: 7px;
  padding: 2px 0 4px 14px;
  border-left: 2px solid var(--accent-border);
  background: transparent;
}
```

### 5.2 `TypesetPanel.vue`

- 外层保留 `.panel`，头部改为设置页标题结构：
  - `eyebrow`：整批共用
  - `h2`：批量设置
  - `muted` 描述：应用于队列中的所有书籍；每本书的正文与配图保持独立。
- 用 `.typeset-menu-group` 和 `.typeset-menu-label` 按 3.2 节重新包裹 6 个 L1。
- `文字规则` 继续使用 `TypesetSection`，传 `:level="2"`，不传 `icon`。
- 将当前嵌套的 `自定义 CSS`、`脚注样式`、`裁切与尺寸` 3 个 `TypesetSection` 改为静态字段组：`<div class="typeset-field-group"><h3 class="group-title">…</h3> …</div>`。
- 为其余长内容补静态字段组标题（不折叠）：
  - 简排预设：`新建预设`、`已保存的预设`
  - 阅读版式与 CSS：`页面与行距`、`章标题与首字`、`自定义 CSS`
  - 字体、文字规则与脚注：`字体槽`、（L2 文字规则）、`脚注样式`
  - 图片布局与尺寸：`插入顺序`、`章头边缘`、`裁切与尺寸`
  - 独立目录页：`目录页设置`、`背景与尺寸`（仅 `s.tocPageSize` 时显示）
  - 图片与字体压缩：`图片压缩`、`字体`、`目标体积`
- 文字规则卡、字体列表行改用 L3 卡片/列表样式（见 5.4），不要继续用 `.item.font-advanced-options` 组合类。
- 保留现有 `layout-toggles`、`field-action`、`.typeset-modes` 等可用布局类；移除不再使用的 scoped 样式。

### 5.3 `TypesetBookPanel.vue`

- 外层头部改为：
  - `eyebrow`：逐本编辑
  - `h2`：单本编辑
  - `muted` 描述：仅作用于当前书籍；修改会自动保存为本机草稿。
  - 右侧草稿状态 `.queue-count` 保留现有逻辑与文案。
- `.typeset-current` 改为独立信息条：`display: flex; align-items: center; gap: 10px; padding: 10px 12px; border: 1px solid var(--border-subtle); border-radius: 10px; background: var(--surface-muted)`；文件名 `13.5px / 600`，`min-width: 0`，允许换行；`file-tag` 保留。
- 按 3.2 节用 3 组 `.typeset-menu-group` 包裹 L1；`v-if` 条件保持原样，但条件为假的组不要渲染空标题。
- 为长内容补静态字段组标题：
  - 封面与插图：`添加图片`；图片条目改为 L3 卡片
  - 章节编辑与预览：`分卷与章节`、`正文`、`章节操作`
  - 全文替换与广告清理：`查找与替换`；`广告规则` 保留为 L2（传 `:level="2"`），内部广告规则条目改为 L3 卡片
- `章节编辑与预览` 的 `open`、`@toggle="previewOpen = ..."`、`SettingToggle`、预览组件和全部 `v-model` 原样保留。
- 本机草稿列表项改为紧凑的 L3 卡片（path 12px 次级文字 + 操作行），保持现有确认删除/取消逻辑。

### 5.4 公共样式 `frontend/src/style.css`

在「Typeset shared fields」区域补充或整理：

- `.typeset-fields` 的直接子项间距统一为 12px（当前为 6px）。
- 新增菜单分组：
  - `.typeset-menu-group`：`display: grid; gap: 6px; min-width: 0`
  - `.typeset-menu-label`：11px / 650 / 次级色 / 0.08em 字距 / `margin: 0 0 0 2px`
  - `.typeset-menu-list`：`display: grid; gap: 8px; min-width: 0`
- 新增静态字段组：
  - `.typeset-field-group`：`display: grid; gap: 12px; min-width: 0`
  - `.typeset-field-group + .typeset-field-group`：`border-top: 1px solid var(--border-subtle); padding-top: 14px`
  - `.group-title`：13px / 600，`margin: 0`；如带右侧状态，用 `.group-meta`（12px 次级色，`margin-left: auto`）
  - 删除依赖“直接兄弟 `:first-child`”的旧规则，避免包裹字段组后分隔线错位。
- 新增 L3 卡片：
  - `.typeset-card`：白底、1px `--border-subtle`、10px 圆角、14px 内边距、内部 12px 间距、`min-width: 0`
  - `.typeset-card-head`：flex 换行，标题 `13.5px / 600` 占 `flex: 1 1 140px`，操作区右对齐
  - `.typeset-card-actions`：flex 换行、8px 间距、`margin-left: auto`
  - `.typeset-list-row`（字体列表等单行条目）：白底、1px 边框、9px 圆角、10px 12px 内边距，文字与操作左右分布
- 清理不再使用的 `.typeset-fields .item` 依赖；不要影响 `.font-advanced-options` 在其他页面的既有样式。
- 不要新增 `overflow: hidden` 到 `.typeset-card`；下拉菜单需要溢出。

## 6. 页面级完善（与其他页面保持同一设计语言）

1. **标题结构**：两个面板统一为设置页的 `eyebrow` + `h2` + `muted` 描述结构；`.panel-head` 顶部对齐（`align-items: flex-start`），描述单独成行，不再把说明放在标题右侧。
2. **当前书信息条**：按 5.3 节做成凹入卡片，与 `.engine-status-card` / `.settings-preference-card` 同属一个视觉家族（muted 底 + 细边框 + 10px 圆角）。
3. **按钮层级不变**：主配置操作继续 `.secondary-btn`，移除/删除继续 `.ghost-btn`；不要在卡片里引入新的按钮色或阴影。
4. **与设置页一致**：继续使用 18px 面板内边距、14–16px 模块间距、10px 内卡片圆角；不要为了“精致”添加渐变、毛玻璃、大阴影或装饰图标。
5. **深色模式**：只使用 token；检查 `--surface-muted` 内容区与 `--surface-panel` 卡片、`--accent-soft` 图标块在深色下的层次与对比度。
6. **预览区**：`TypesetChapterPreview` 已有的 `.typeset-modes` 分段样式保留；若当前 `typeset-modes` 与设置页 `.theme-segmented-control` 有细微差异，统一为同样的圆角/内边距语言即可，不重做预览逻辑。

## 7. 响应式、可访问性与动效

- **320px / 容器 ≤340px**：L1 summary 使用 grid 布局，`value` 移到标题下方；图标与箭头跨两行垂直居中；内容区内边距降为 12px；L2 保持 flex，允许摘要值换行。
- **触屏**：summary 最小高度 L1 52px、L2 44px，满足 44px 触控目标；已存在的 `@media (pointer: coarse)` 全局按钮规则继续生效。
- **键盘**：保留原生 `<details>/<summary>`；Enter/Space 可展开收起；焦点顺序、`aria-labelledby`、`role="group"` 不变；不要隐藏键盘焦点。
- **鼠标点击**：点击展开后不应留下焦点矩形；若 WebKit 下仍出现焦点框，确认不是 `[open]` 背景或 `:active` 颜色导致，不要通过全局 `outline: none` 掩盖键盘焦点。
- **动效**：只保留箭头旋转 160ms 与悬停背景 140ms；不做高度展开动画；遵守现有 `prefers-reduced-motion` 全局规则。
- **语义**：展开状态由“内容出现 + 箭头旋转”表达，不只依赖颜色；摘要值与标题均保留在可访问名称中。

## 8. 执行步骤

1. `git status` / `git diff` 确认当前未提交改动；不要回退现有 `TypesetSection` 方向和已有修改。
2. 重构 `TypesetSection.vue`：显式 `level`、分 tier 模板与 scoped 样式、去掉展开矩形块，保留 fallthrough。
3. 更新 `style.css`：菜单分组、静态字段组、L3 卡片/列表行、间距，清理冲突的旧选择器。
4. 重排 `TypesetPanel.vue`：分组标题、L1 顺序、静态字段组、仅保留 `文字规则` 为 L2。
5. 重排 `TypesetBookPanel.vue`：分组标题、当前书信息条、静态字段组、仅保留 `广告规则` 为 L2、L3 条目卡。
6. 同步 `assets/docs/development/UI_DESIGN_GUIDELINES.md` 的「书籍简排」与「任务页」说明，写明“折叠菜单最多两层；展开不改变标题行背景；L1/L2/L3 的角色”。
7. 运行校验命令并做人工视觉检查。

涉及文件：

- `frontend/src/components/TypesetSection.vue`
- `frontend/src/components/TypesetPanel.vue`
- `frontend/src/components/TypesetBookPanel.vue`
- `frontend/src/style.css`
- `frontend/src/components/TypesetChapterPreview.vue`（仅确认 `.typeset-modes` 样式一致，无功能改动）
- `assets/docs/development/UI_DESIGN_GUIDELINES.md`

不需要改：Rust、`proto/`、`epub_tool_core/`、任务执行逻辑。

## 9. 验收标准

### 自动检查

```bash
npm --prefix frontend run build
npm --prefix frontend run build:mobile
```

若仓库规范要求，再执行现有协议与 Rust 检查（本改动不改协议时至少确认 `npm run protocol:check` 通过）。

### 人工验收（浅色 + 深色）

1. **层级可辨**：页面中只能看到两级可折叠菜单；`文字规则` / `广告规则` 之外没有嵌套折叠项；静态字段组没有箭头且不可点击。
2. **展开态**：打开任一 L1 后，标题行仍为白底、无内描边、无整块灰色选中矩形；只有内容区变为 `--surface-muted`；图标块为浅色 `--accent-soft`，不是实底强调色。
3. **层级差异**：L1 有图标块和白卡边框；L2 无图标、无卡片、左侧箭头 + 缩进竖线；L3 是灰底上的白色卡片；三者截图对比明显。
4. **分组**：批量设置 3 组、单本编辑 3 组（按条件显示）；组标题是静态文字，不抢过 L1 标题的视觉权重。
5. **交互**：鼠标点击展开后无残留矩形焦点框；键盘 Tab 到 summary 时有清晰、圆角贴合的焦点环；Enter/Space 正常切换；`SettingSelect` 下拉菜单不被卡片裁切。
6. **窄屏**：320px 与容器 ≤340px 下标题、摘要值、箭头不重叠、不溢出；长中文标题自然换行。
7. **模式**：Android / mobile mode 构建通过；触屏下箭头、按钮、开关点击区域不小于 44px。
8. **回归**：简排预设保存/应用/更新/删除、字体添加/移除、文字规则增删、章头边缘切换、目录页开关、封面与插图添加/移除、章节编辑/预览切换、查找替换、广告规则增删、草稿恢复/删除全部行为与改前一致。
