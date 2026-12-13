<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useTaskBridge } from "../composables/useTaskBridge";
import {
  chapterRules,
  type useTypeset,
  type Book,
} from "../composables/useTypeset";
import type { EngineRequestJson } from "../generated/epub_tool/v1/engine_pb";

const props = defineProps<{
  studio: ReturnType<typeof useTypeset>;
  path?: string;
  mobile: boolean;
  running: boolean;
}>();
const s = props.studio.settings;
const chapterRule = props.studio.chapter;
const { stageSourceForTask } = useTaskBridge();
const book = computed(() =>
  props.path ? props.studio.books.get(props.path) : undefined,
);
const index = ref(0),
  busy = ref(false),
  error = ref(""),
  scan = ref(""),
  find = ref(""),
  replacement = ref(""),
  regex = ref(false);
const chapter = computed(() => book.value?.chapters[index.value]);
const editor = ref<HTMLTextAreaElement>();
const slot = ref("body");
const selection = ref("");
const filename = (path: string) => path.split(/[\\/]/).pop();
watch(
  () => props.path,
  () => {
    index.value = 0;
    error.value = scan.value = selection.value = "";
  },
);
watch(index, () => (selection.value = ""));
async function edit(action = "") {
  const path = props.path;
  if (!path) return;
  busy.value = true;
  error.value = scan.value = "";
  try {
    const request: EngineRequestJson = {
      protocolVersion: "PROTOCOL_VERSION_V1",
      requestId: crypto.randomUUID(),
      readBook: {
        path,
        action,
        pattern: s.pattern,
        book: book.value,
        find: find.value,
        replacement: replacement.value,
        regex: regex.value,
      },
    };
    const result = await invoke<{ book: Book }>("read_book", { request });
    if (path !== props.path) return;
    if (action === "scan") {
      scan.value =
        result.book.chapters.map((c) => c.title + "\n" + c.text).join("\n") ||
        "没有匹配项";
      return;
    }
    props.studio.books.set(path, result.book);
    index.value = 0;
    selection.value = "";
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
function insert() {
  if (book.value)
    book.value.chapters.splice(++index.value, 0, {
      title: "新章节",
      text: "",
      volume: "",
    });
}
function remove(merge = false) {
  if (!book.value || !chapter.value) return;
  const chapters = book.value.chapters;
  if (merge) chapters[index.value - 1].text += "\n" + chapter.value.text;
  chapters.splice(index.value, 1);
  index.value = Math.max(0, index.value - 1);
}
function mark() {
  const el = editor.value;
  if (!chapter.value || !el || !selection.value) return;
  const { selectionStart: start, selectionEnd: end } = el;
  const text = chapter.value.text;
  chapter.value.text =
    text.slice(0, start) +
    "{{font:" +
    slot.value +
    "|" +
    text.slice(start, end) +
    "}}" +
    text.slice(end);
  selection.value = "";
}
const ads = {
  网址: String.raw`(?im)^.*(?:https?://|www\.).*$`,
  本站推广: "(?m)^.*(?:本站首发|本书来自|最新网址|请记住本站).*$",
  关注推广: "(?m)^.*(?:微信公众号|扫码关注|关注公众号).*$",
  下载推广: "(?m)^.*(?:下载本站|手机用户请浏览|无弹窗阅读).*$",
};
const presets = {
  中文引号: "“[^”]+”|「[^」]+」|『[^』]+』",
  英文引号: `"[^"]+"|'[^']+'`,
  括号: "（[^）]+）|【[^】]+】",
  作者有话说: "^作者有话说",
  自定义: "",
};
const roles = {
  cover: "封面",
  header: "章头图",
  inline: "正文插图",
  full: "全屏插图",
  toc: "目录背景",
};
const metadata = {
  title: "书名",
  author: "作者",
  publisher: "出版社",
  isbn: "ISBN",
  date: "出版日期",
  tags: "标签（逗号分隔）",
};
const layout = {
  top: "上边距 %",
  right: "右边距 %",
  bottom: "下边距 %",
  left: "左边距 %",
  spacing: "段距 em",
  line: "行高倍数",
  indent: "缩进 em",
};
const dimensions = {
  headerHeight: "头图最大高度 px",
  headerMargin: "头图下间距 em",
  coverWidth: "封面最大宽度 px",
  tocSize: "目录背景尺寸 %",
  opacity: "目录底色不透明度 %",
  fade: "底部渐隐 %",
};
const snippets = {
  两端对齐: "p{text-align:justify}",
  标题左对齐: "h1{text-align:left}",
  段间分隔: "p+p{border-top:1px dotted currentColor}",
};
async function add(role: string, anchor = "") {
  const font = role === "font";
  try {
    const selected = await open({
      multiple: false,
      filters: [
        font
          ? { name: "字体", extensions: ["ttf", "otf"] }
          : { name: "图片", extensions: ["jpg", "jpeg", "png", "webp"] },
      ],
    });
    if (!selected) return;
    const path = props.mobile
      ? await stageSourceForTask(selected, font ? "font" : "image")
      : selected;
    if (font) {
      const used = s.fonts.find((f) => f.slot === slot.value);
      if (used) used.path = path;
      else s.fonts.push({ slot: slot.value, path });
    } else {
      if (role === "cover")
        s.images = s.images.filter((a) => a.role !== "cover");
      s.images.push({
        role,
        path,
        chapters: anchor ? String(index.value + 1) : "",
        anchor,
        paragraph: 1,
        width: 100,
        align: "none",
        every: 0,
      });
    }
  } catch (e) {
    error.value = String(e);
  }
}
</script>
<template>
  <fieldset class="studio settings-stack" :disabled="busy || running">
    <legend>精排设置</legend>
    <p v-if="error" class="problem" role="alert">{{ error }}</p>
    <label>
      TXT 切章规则
      <select v-model="chapterRule.selected">
        <option
          v-for="rule in chapterRules"
          :key="rule.label"
          :value="rule.pattern"
        >
          {{ rule.label }}
        </option>
        <option value="custom">自定义正则</option>
      </select>
    </label>
    <label v-if="chapterRule.selected === 'custom'">
      自定义章节正则
      <input
        v-model="chapterRule.custom"
        spellcheck="false"
        placeholder="例如 ^第[0-9]+篇，留空自动识别"
      />
    </label>
    <p v-if="book" class="muted">
      已读取的书籍需点击「重新切章」才能应用新规则，重新切章会清除分卷。
    </p>
    <details open>
      <summary>当前书籍 · {{ path ? filename(path) : "未选择" }}</summary>
      <div class="settings-stack">
        <p class="muted">
          可直接批量生成。编辑内容仅保留到移出队列或关闭应用。
        </p>
        <button
          class="secondary-btn"
          v-if="!book"
          :disabled="!path"
          @click="edit()"
        >
          {{ busy ? "正在读取…" : "读取并编辑章节" }}
        </button>
        <template v-else>
          <div class="grid">
            <label v-for="(label, key) in metadata" :key="key"
              >{{ label }}<input v-model="book[key]"
            /></label>
          </div>
          <label>简介<textarea v-model="book.description" rows="2" /></label>
          <label
            >章节（共 {{ book.chapters.length }} 章）<select v-model="index">
              <option v-for="(c, i) in book.chapters" :key="i" :value="i">
                {{ i + 1 }} · {{ c.title }}
              </option>
            </select></label
          >
          <template v-if="chapter">
            <div class="grid">
              <label
                >分卷<input
                  v-model="chapter.volume"
                  placeholder="留空不分卷" /></label
              ><label>章名<input v-model="chapter.title" /></label>
            </div>
            <label
              >正文<textarea
                ref="editor"
                v-model="chapter.text"
                rows="10"
                @select="
                  selection =
                    editor?.value.slice(
                      editor.selectionStart,
                      editor.selectionEnd,
                    ) || ''
                "
                @input="selection = ''"
              />
            </label>
            <p class="muted" v-pre>
              每行一段。使用 {{注:内容}} 添加脚注。选中一段文字可换字体或插图。
            </p>
            <div v-if="selection" class="actions">
              <select v-model="slot" aria-label="选区字体">
                <option v-for="f in s.fonts" :key="f.slot">
                  {{ f.slot }}
                </option></select
              ><button
                class="secondary-btn"
                :disabled="!s.fonts.some((f) => f.slot === slot)"
                @click="mark"
              >
                应用字体</button
              ><button class="secondary-btn" @click="add('inline', selection)">
                选段后插图
              </button>
            </div>
            <div class="actions">
              <button class="secondary-btn" @click="insert">插入章</button
              ><button
                class="secondary-btn"
                :disabled="!index"
                @click="remove(true)"
              >
                并入上一章</button
              ><button
                class="secondary-btn"
                :disabled="book.chapters.length === 1"
                @click="remove()"
              >
                删除本章
              </button>
            </div>
          </template>
          <div class="actions">
            <button class="secondary-btn" @click="edit('split')">
              重新切章</button
            ><button class="secondary-btn" @click="edit('merge')">
              合并相邻同名章</button
            ><button class="secondary-btn" @click="edit('normalize')">
              规范数字标题
            </button>
          </div>
          <details>
            <summary>全文替换与广告清理</summary>
            <div class="settings-stack">
              <div class="actions">
                <button
                  class="secondary-btn"
                  v-for="(pattern, label) in ads"
                  :key="label"
                  @click="
                    find = pattern;
                    regex = true;
                    replacement = '';
                  "
                >
                  {{ label }}
                </button>
              </div>
              <label>查找<input v-model="find" /></label
              ><label
                >替换为<input v-model="replacement" placeholder="留空删除"
              /></label>
              <label
                ><input type="checkbox" v-model="regex" />使用正则表达式</label
              >
              <div class="actions">
                <button class="secondary-btn" @click="edit('scan')">
                  扫描正文</button
                ><button class="secondary-btn" @click="edit('replace')">
                  替换全书及章名
                </button>
              </div>
              <textarea
                v-if="scan"
                :value="scan"
                rows="5"
                aria-label="匹配结果"
                readonly
              />
            </div>
          </details>
        </template>
      </div>
    </details>
    <p class="muted">以下设置应用于队列中所有书籍。</p>
    <details>
      <summary>阅读版式与 CSS</summary>
      <div class="settings-stack">
        <div class="grid">
          <label v-for="(label, key) in layout" :key="key"
            >{{ label
            }}<input type="number" min="0" step="0.1" v-model.number="s[key]"
          /></label>
        </div>
        <label><input type="checkbox" v-model="s.drop" />首字下沉</label>
        <div class="actions">
          <button
            class="secondary-btn"
            v-for="(css, label) in snippets"
            :key="label"
            @click="s.css += '\n' + css"
          >
            {{ label }}
          </button>
        </div>
        <label>追加 CSS<textarea v-model="s.css" rows="5" /></label>
      </div>
    </details>
    <details>
      <summary>字体、文字规则与脚注</summary>
      <div class="settings-stack">
        <p class="muted">
          自动保存字体与规则。请确认字体允许嵌入。body 正文、title 章名、toc
          目录、dlg 对话，也可自定义槽名。
        </p>
        <label>字体槽<input list="font-slots" v-model="slot" /></label>
        <datalist id="font-slots">
          <option
            v-for="name in new Set([
              'body',
              'title',
              'toc',
              'dlg',
              ...s.fonts.map((f) => f.slot),
            ])"
            :key="name"
          >
            {{ name }}
          </option>
        </datalist>
        <button class="secondary-btn" @click="add('font')" :disabled="!slot">
          选择或替换字体
        </button>
        <div class="actions" v-for="(font, i) in s.fonts" :key="font.slot">
          <span>{{ font.slot }} · {{ filename(font.path) }}</span
          ><button class="ghost-btn" @click="s.fonts.splice(i, 1)">移除</button>
        </div>
        <div class="actions">
          <button
            class="secondary-btn"
            v-for="(pattern, label) in presets"
            :key="label"
            @click="
              s.rules.push({
                pattern,
                slot: 'dlg',
                size: 1,
                color: '',
                bold: false,
                italic: false,
                block: label === '作者有话说',
              })
            "
          >
            ＋{{ label }}
          </button>
        </div>
        <div
          class="item font-advanced-options"
          v-for="(rule, i) in s.rules"
          :key="i"
        >
          <label>匹配正则<input v-model="rule.pattern" /></label>
          <div class="grid">
            <label>字体槽<input list="font-slots" v-model="rule.slot" /></label
            ><label
              >颜色<input v-model="rule.color" placeholder="跟随正文" /></label
            ><label
              >字号 em<input
                type="number"
                min="0.1"
                step="0.1"
                v-model.number="rule.size"
            /></label>
          </div>
          <div class="actions">
            <label><input type="checkbox" v-model="rule.block" />整段</label
            ><label><input type="checkbox" v-model="rule.bold" />粗体</label
            ><label><input type="checkbox" v-model="rule.italic" />斜体</label
            ><button class="ghost-btn" @click="s.rules.splice(i, 1)">
              移除
            </button>
          </div>
        </div>
        <label
          >脚注标记<select v-model="s.noteIcon">
            <option value="">文字编号</option>
            <option
              v-for="icon in [
                '查看',
                '船',
                '书',
                '树',
                '树叶',
                '数据',
                '小鸟',
                '音符',
              ]"
              :key="icon"
            >
              {{ icon }}
            </option>
          </select></label
        >
        <label
          >脚注 CSS 属性<input
            v-model="s.noteCss"
            placeholder="例如 font-size: .85em"
        /></label>
      </div>
    </details>
    <details>
      <summary>封面、章头图与插图 · {{ s.images.length }}</summary>
      <div class="settings-stack">
        <div class="actions">
          <button
            class="secondary-btn"
            v-for="(label, role) in roles"
            :key="role"
            @click="add(role)"
          >
            ＋{{ label }}
          </button>
        </div>
        <div
          class="item font-advanced-options"
          v-for="(img, i) in s.images"
          :key="i"
        >
          <strong
            >{{ roles[img.role as keyof typeof roles] }} ·
            {{ filename(img.path) }}</strong
          >
          <template v-if="!['cover', 'toc'].includes(img.role)">
            <label
              >指定章节<input
                v-model="img.chapters"
                placeholder="如 1-20,25，留空全书轮用"
            /></label>
            <label
              >宽度 %<input
                v-model.number="img.width"
                type="number"
                min="1"
                max="100"
            /></label>
            <template v-if="img.role !== 'header'">
              <label
                >定位文字<input
                  v-model="img.anchor"
                  placeholder="在含该文字的首段后插入"
              /></label>
              <template v-if="img.role === 'inline'">
                <label
                  >段号（未填定位文字时）<input
                    v-model.number="img.paragraph"
                    type="number"
                    min="1"
                /></label>
                <label
                  >环绕<select v-model="img.align">
                    <option value="none">独立</option>
                    <option value="left">靠左</option>
                    <option value="right">靠右</option>
                  </select></label
                >
              </template>
              <label v-else
                >每隔几章插入（0 不限）<input
                  v-model.number="img.every"
                  type="number"
                  min="0"
              /></label> </template
          ></template>
          <button class="ghost-btn" @click="s.images.splice(i, 1)">移除</button>
        </div>
        <strong>章头边缘</strong>
        <div class="edges">
          <button
            class="secondary-btn"
            v-for="edge in [
              '方正',
              '云边',
              '雾边',
              '拖墨',
              '糙圆',
              '晕染',
              '胶片',
              '撕边',
              '撕框',
              '笔刷',
              '毛边',
            ]"
            :key="edge"
            :aria-pressed="s.edge === edge"
            @click="s.edge = edge"
          >
            <img :src="'/typeset/' + edge + '.png'" alt="" loading="lazy" />{{
              edge
            }}
          </button>
        </div>
        <label
          ><input type="checkbox" v-model="s.trim" />裁去章头图底部留白</label
        >
        <div class="grid">
          <label v-for="(label, key) in dimensions" :key="key"
            >{{ label
            }}<input
              type="number"
              min="0"
              :step="key === 'headerMargin' ? 0.1 : 1"
              v-model.number="s[key]"
          /></label>
        </div>
      </div>
    </details>
    <details>
      <summary>图片与字体压缩</summary>
      <div class="settings-stack">
        <label
          >JPEG 质量<input
            type="number"
            min="1"
            max="100"
            v-model.number="s.quality"
        /></label>
        <label
          >图片最长边 px<input type="number" min="0" v-model.number="s.longest"
        /></label>
        <label
          >PNG 色数<select v-model="s.colors">
            <option :value="0">原色</option>
            <option v-for="c in [256, 128, 64]" :value="c" :key="c">
              {{ c }}
            </option>
          </select></label
        >
        <label
          ><input type="checkbox" v-model="s.woff2" />将子集字体转为
          WOFF2</label
        >
        <label
          >目标体积 KiB<input type="number" min="0" v-model.number="s.targetKb"
        /></label>
        <p class="muted">
          尺寸与体积填 0
          表示不限。超出目标时会逐级降低图片质量和分辨率，保留所有章节和素材。
        </p>
      </div>
    </details>
  </fieldset>
</template>
<style scoped>
.studio,
.settings-stack,
.item {
  min-width: 0;
  grid-template-columns: minmax(0, 1fr);
}

.studio {
  border: 0;
  margin: 0;
  padding: 0;
  color: var(--text-primary);
}

legend,
summary {
  font-weight: 650;
}

/* legend 位于 fieldset 的网格之外，单独补齐一档间距。 */
legend {
  padding: 0;
  margin-bottom: var(--layout-gap-3);
}

details {
  border-top: 1px solid var(--border-subtle);
  min-width: 0;
}

summary {
  cursor: pointer;
  color: var(--accent-dark);
  padding-top: var(--layout-gap-3);
}

summary + .settings-stack {
  margin-top: var(--layout-gap-3);
}

.grid,
.edges {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 132px), 1fr));
  gap: var(--layout-gap-3) var(--layout-gap-2);
  align-items: end;
}

.edges {
  grid-template-columns: repeat(auto-fit, minmax(82px, 1fr));
}

.edges button {
  flex-direction: column;
  gap: var(--layout-gap-1);
  padding: var(--layout-pad-sm);
}

.edges img {
  width: 100%;
  aspect-ratio: 2;
}

.edges button[aria-pressed="true"] {
  background: var(--accent);
  color: var(--on-accent);
}

.actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--layout-gap-3) var(--layout-gap-2);
}

button {
  max-width: 100%;
  white-space: normal;
}

label {
  display: grid;
  gap: var(--layout-gap-3);
  min-width: 0;
}

label:has(input[type="checkbox"]) {
  display: flex;
  align-items: center;
  min-height: var(--touch-target-min, 24px);
  cursor: pointer;
}

input[type="checkbox"] {
  accent-color: var(--accent);
  flex: none;
  width: 18px;
  height: 18px;
  margin: 0;
}

input:not([type="checkbox"]),
textarea,
select {
  width: 100%;
  min-width: 0;
  border: 1px solid var(--border-control);
  background: var(--surface-panel);
  color: var(--text-primary);
  border-radius: var(--layout-radius-sm);
  padding: var(--layout-gap-2) var(--layout-pad-md);
  font: inherit;
}

textarea {
  line-height: 1.7;
  resize: vertical;
}

.problem {
  margin: 0;
  color: var(--danger);
}

@media (max-width: 900px), (pointer: coarse) {
  summary,
  button,
  label:has(input[type="checkbox"]),
  input:not([type="checkbox"]),
  select {
    min-height: 44px;
  }
}
</style>
