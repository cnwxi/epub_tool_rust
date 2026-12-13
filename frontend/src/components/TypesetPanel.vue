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

import SettingToggle from "./SettingToggle.vue";
import SettingSelect from "./SettingSelect.vue";

const props = defineProps<{
  studio: ReturnType<typeof useTypeset>;
  path?: string;
  mobile: boolean;
  running: boolean;
}>();
const s = props.studio.settings;
const emit = defineEmits<{ restore: [path: string] }>();
const { drafts, profile } = props.studio;
const deleting = ref("");
const splitOptions = [
  ...chapterRules.map((rule) => ({ label: rule.label, value: rule.pattern })),
  { label: "自定义正则", value: "custom" },
];
const names = (values: string[]) =>
  values.map((value) => ({ value, label: value }));
const fontOptions = computed(() => names(s.fonts.map((f) => f.slot)));
const optionalFonts = computed(() => [{value:"", label:"跟随正文"}, ...fontOptions.value]);
const slots = computed(() =>
  names([
    ...new Set(["body", "title", "toc", "dlg", ...s.fonts.map((f) => f.slot)]),
  ]),
);
const noteOptions = [
  { value: "", label: "文字编号" },
  ...names(["查看", "船", "书", "树", "树叶", "数据", "小鸟", "音符"]),
];
const alignment = [
  { value: "none", label: "独立" },
  { value: "left", label: "靠左" },
  { value: "right", label: "靠右" },
];
const placement = [
  { value: "", label: "跟随批量设置" },
  { value: "before", label: "之前" },
  { value: "after", label: "之后" },
];
const colors = [0, 256, 128, 64].map((value) => ({
  value,
  label: value ? String(value) : "原色",
}));
const chapterRule = props.studio.chapter;
const { stageSourceForTask } = useTaskBridge();
const book = computed(() =>
  props.path ? props.studio.books.get(props.path) : undefined,
);
const index = ref(drafts.positions.get(props.path || "") ?? 0),
  busy = ref(false),
  error = ref(""),
  scan = ref(""),
  find = ref(""),
  replacement = ref(""),
  regex = ref(false);
const chapter = computed(() => book.value?.chapters[index.value]);
const chapters = computed(
  () =>
    book.value?.chapters.map((c, value) => ({
      value,
      label: value + 1 + " · " + c.title,
    })) ?? [],
);
const editor = ref<HTMLTextAreaElement>();
const slot = ref("body");
const selection = ref("");
const filename = (path: string) => path.split(/[\\/]/).pop();
watch(
  () => props.path,
  () => {
    index.value = drafts.positions.get(props.path || "") ?? 0;
    error.value = scan.value = selection.value = "";
  },
);
watch(index, () => (selection.value = ""));
const adPattern = computed(() => profile.ads
  .filter(rule => rule.enabled && rule.pattern.trim())
  .map(rule => "(?:" + rule.pattern + ")").join("|"));
const scannedAds = ref(false);
watch([book, index], ([current, position]) => {
  scannedAds.value = false;
  scan.value = "";
  if (current && props.path) drafts.save(props.path, current, position);
}, { deep: true });
watch(adPattern, () => { scannedAds.value = false; scan.value = ""; });
async function manageDraft(path: string, remove = false) {
  busy.value = true;
  error.value = "";
  try {
    if (remove) {
      await drafts.remove(path);
      deleting.value = "";
    } else {
      await drafts.restore(path);
      emit("restore", path);
      index.value = drafts.positions.get(path) ?? 0;
    }
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
async function edit(action = "", ads = false) {
  const path = props.path;
  if (!path) return;
  busy.value = true;
  error.value = scan.value = "";
  scannedAds.value = false;
  try {
    const request: EngineRequestJson = {
      protocolVersion: "PROTOCOL_VERSION_V1",
      requestId: crypto.randomUUID(),
      readBook: {
        path,
        action,
        pattern: s.pattern,
        book: book.value,
        find: ads ? adPattern.value : find.value,
        replacement: ads ? "" : replacement.value,
        regex: ads || regex.value,
      },
    };
    const result = await invoke<{ book: Book }>("read_book", { request });
    if (path !== props.path) return;
    if (action === "scan") {
      scannedAds.value = ads && result.book.chapters.length > 0;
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
      tocParent: false,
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
  const text = el.value;
  if (text.slice(start, end) !== selection.value) return;
  const selected = selection.value;
  const prefix = text.slice(0, start);
  if (
    selected.includes("{{") || selected.includes("}") ||
    prefix.lastIndexOf("{{") > prefix.lastIndexOf("}}") ||
    (prefix.endsWith("{") && selected.startsWith("{"))
  ) {
    error.value = "请避开已有的字体或脚注标记，再选择正文。";
    return;
  }
  const marked = selected.replace(/[^\n]+/g, line =>
    line.trim() ? "{{font:" + slot.value + "|" + line + "}}" : line,
  );
  chapter.value.text = text.slice(0, start) + marked + text.slice(end);
  error.value = "";
  selection.value = "";
}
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
  headerRotation: "轮换章数（0 固定）",
  headerTop: "头图上间距 em",
  headerRight: "头图右间距 em",
  headerLeft: "头图左间距 em",
  headerHeight: "头图最大高度 px",
  headerWidth: "头图最大宽度 px",
  fullWidth: "全屏图最大宽度 px",
  fullHeight: "全屏图最大高度 px",
  inlineWidth: "正文图最大宽度 px",
  headerMargin: "头图下间距 em",
  coverWidth: "封面最大宽度 px",
  fade: "底部渐隐 %",
};
const snippets = {
  两端对齐: "p{text-align:justify}",
  标题左对齐: "h1{text-align:left}",
  段间分隔: "p+p{border-top:1px dotted currentColor}",
};
async function add(role: string, anchor = "") {
  let paragraph = 1;
  const chapterNumber = index.value + 1;
  if (anchor && editor.value) {
    const el = editor.value;
    const first = anchor.search(/\S/);
    if (first < 0 || el.value.slice(el.selectionStart, el.selectionEnd) !== anchor) return;
    // Match the exporter's non-empty paragraph numbering, even across blank lines.
    const prefix = el.value.slice(0, el.selectionStart + first + 1);
    paragraph = prefix.split("\n").filter(line => line.trim()).length;
    anchor = anchor.trim().split("\n", 1)[0].trim();
  }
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
        chapters: anchor ? String(chapterNumber) : "",
        anchor,
        paragraph,
        width: 100,
        align: "none",
        every: 0,
        placement: "",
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
    <p v-if="profile.error" class="problem" role="alert">{{ profile.error }}</p>
    <p v-if="drafts.state.error" class="problem" role="alert">{{ drafts.state.error }}</p>
    <details v-if="drafts.state.paths.length">
      <summary>本机草稿 · {{ drafts.state.paths.length }}</summary>
      <div class="settings-stack">
        <div v-for="saved in drafts.state.paths" :key="saved" class="settings-stack">
          <span style="overflow-wrap: anywhere">{{ saved }}</span>
          <div class="actions">
            <button class="secondary-btn" :disabled="studio.books.has(saved)" @click="manageDraft(saved)">
              {{ studio.books.has(saved) ? "编辑中" : "恢复到队列" }}
            </button>
            <button v-if="deleting !== saved" class="ghost-btn" @click="deleting = saved">删除草稿</button>
            <template v-else>
              <button class="ghost-btn" @click="manageDraft(saved, true)">确认删除</button>
              <button class="ghost-btn" @click="deleting = ''">取消</button>
            </template>
          </div>
        </div>
      </div>
    </details>
    <SettingSelect
      label="TXT 切章规则"
      v-model="chapterRule.selected"
      :options="splitOptions"
    />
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
        <p v-if="book && !drafts.state.error" class="muted" role="status">
          {{ drafts.state.pending ? "草稿保存中…" : path && drafts.state.paths.includes(path) ? "草稿已保存在本机" : "草稿已删除，继续编辑将重新保存" }}
        </p>
        <button v-if="book && path && drafts.state.error" class="secondary-btn" @click="drafts.save(path, book, index)">重试保存</button>
        <button v-if="!book && path && drafts.state.paths.includes(path)" class="secondary-btn" @click="manageDraft(path)">恢复本机草稿</button>
        <button
          class="secondary-btn"
          v-if="!book"
          :disabled="!path || !drafts.state.ready || drafts.state.paths.includes(path)"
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
          <details>
            <summary>书前与书后说明</summary>
            <div class="settings-stack">
              <label>书前说明<textarea v-model="book.frontMatter" rows="4" /></label>
              <label>书后说明<textarea v-model="book.backMatter" rows="4" /></label>
            </div>
          </details>
          <SettingSelect
            :label="`章节（共 ${book.chapters.length} 章）`"
            v-model="index"
            :options="chapters"
          />
          <template v-if="chapter">
            <div class="grid">
              <label
                >分卷<input
                  v-model="chapter.volume"
                  placeholder="上部 › 第一卷" /></label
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
              <SettingSelect
                label="选区字体"
                v-model="slot"
                :options="fontOptions"
              /><button
                class="secondary-btn"
                :disabled="!s.fonts.some((f) => f.slot === slot)"
                @click="mark"
              >
                应用字体</button
              ><button class="secondary-btn" @click="add('inline', selection)">
                {{ s.inlineBefore ? "选段前插图" : "选段后插图" }}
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
              <label>查找<input v-model="find" /></label
              ><label
                >替换为<input v-model="replacement" placeholder="留空删除"
              /></label>
              <SettingToggle v-model="regex">使用正则表达式</SettingToggle>
              <div class="actions">
                <button class="secondary-btn" @click="edit('scan')">
                  扫描正文</button
                ><button class="secondary-btn" @click="edit('replace')">
                  替换全书及章名
                </button>
              </div>
              <details>
                <summary>广告规则 · {{ profile.ads.length }}</summary>
                <div class="settings-stack">
                  <div class="item font-advanced-options" v-for="(rule, i) in profile.ads" :key="i">
                    <label>规则名称<input v-model="rule.name" /></label>
                    <label>广告正则<input v-model="rule.pattern" spellcheck="false" /></label>
                    <div class="actions">
                      <SettingToggle v-model="rule.enabled">启用</SettingToggle>
                      <button class="ghost-btn" @click="profile.ads.splice(i, 1)">移除</button>
                    </div>
                  </div>
                  <div class="actions">
                    <button class="secondary-btn" @click="profile.ads.push({ name: '自定义', pattern: '', enabled: true })">新增规则</button>
                    <button class="secondary-btn" :disabled="!adPattern" @click="edit('scan', true)">扫描广告</button>
                  </div>
                </div>
              </details>
              <textarea
                v-if="scan"
                :value="scan"
                rows="5"
                aria-label="匹配结果"
                readonly
              />
              <button v-if="scannedAds" class="secondary-btn" @click="edit('clean_ads', true)">删除匹配的正文行</button>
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
        <label>章标题字号 em<input type="number" min="0.1" step="0.01" v-model.number="s.titleSize" /></label>
        <SettingToggle v-model="s.titleBold">章标题加粗</SettingToggle>
        <SettingToggle v-model="s.drop">首字下沉</SettingToggle>
        <div class="grid" v-if="s.drop">
          <SettingSelect label="首字字体" v-model="s.dropSlot" :options="optionalFonts"/>
          <label>首字字号 em<input type="number" min="1" step="0.1" v-model.number="s.dropSize"/></label>
          <label>首字颜色<input v-model="s.dropColor" placeholder="跟随正文"/></label>
        </div>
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
        <SettingSelect
          editable
          label="字体槽"
          v-model="slot"
          :options="slots"
        />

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
          <SettingToggle :model-value="!rule.disabled" @update:model-value="rule.disabled = !$event">启用文字规则 {{ i+1 }}</SettingToggle>
          <label>匹配正则<input v-model="rule.pattern" /></label>
          <div class="grid">
            <SettingSelect
              editable
              label="字体槽"
              v-model="rule.slot"
              :options="slots"
            /><label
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
            <SettingToggle v-model="rule.block">整段</SettingToggle>
            <SettingToggle v-model="rule.bold">粗体</SettingToggle>
            <SettingToggle v-model="rule.italic">斜体</SettingToggle>
            <button class="ghost-btn" @click="s.rules.splice(i, 1)">
              移除
            </button>
          </div>
        </div>
        <SettingSelect
          label="脚注标记"
          v-model="s.noteIcon"
          :options="noteOptions"
        />
        <div class="grid">
          <SettingSelect label="脚注字体" v-model="s.noteSlot" :options="optionalFonts"/>
          <label>脚注字号 em<input type="number" min="0.1" step="0.05" v-model.number="s.noteSize"/></label>
          <label>脚注颜色<input v-model="s.noteColor" placeholder="跟随正文"/></label>
        </div>
        <SettingToggle v-model="s.noteBold">脚注加粗</SettingToggle>
        <SettingToggle v-model="s.noteItalic">脚注斜体</SettingToggle>
        <label>脚注 CSS 属性<input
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
              <SettingSelect
                :label="img.role === 'full' && !img.anchor ? '相对章节位置' : '相对段落位置'"
                v-model="img.placement"
                :options="placement"
              />
              <label
                >定位文字<input
                  v-model="img.anchor"
                  placeholder="按正文中的文字定位"
              /></label>
              <template v-if="img.role === 'inline'">
                <label
                  >段号（同文时优先）<input
                    v-model.number="img.paragraph"
                    type="number"
                    min="1"
                /></label>
                <SettingSelect
                  label="环绕"
                  v-model="img.align"
                  :options="alignment"
                />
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
        <SettingToggle v-model="s.inlineBefore">正文插图放在段前</SettingToggle>
        <SettingToggle v-model="s.fullPageAfter">全屏插图放在章节或定位段落之后</SettingToggle>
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
        <SettingToggle v-model="s.trim">裁去章头图透明边缘和底部留白</SettingToggle>
        <SettingToggle v-model="s.cropHeader">按设定宽高比居中裁切章头图</SettingToggle>
        <SettingToggle v-model="s.cropFull">全屏图超过最大高度时裁去底部</SettingToggle>
        <p class="muted">尺寸填 0 表示不限。默认等比缩小，不放大原图。章头图裁切需要同时设置宽度和高度。</p>
        <div class="grid">
          <label v-for="(label, key) in dimensions" :key="key"
            >{{ label
            }}<input
              type="number"
              min="0"
              :step="label.endsWith('em') ? 0.1 : 1"
              v-model.number="s[key]"
          /></label>
        </div>
      </div>
    </details>
    <details>
      <summary>独立目录页</summary>
      <div class="settings-stack">
        <label>每页章节数（0 关闭）<input type="number" min="0" v-model.number="s.tocPageSize"/></label>
        <p class="muted">填 0 时不在正文前插入目录页，也不打包目录背景图。阅读器的章节导航始终保留。</p>
        <div class="grid" v-if="s.tocPageSize">
          <label>背景轮换页数<input type="number" min="1" v-model.number="s.tocBackgroundInterval"/></label>
          <label>背景最大宽度 px<input type="number" min="0" v-model.number="s.tocBackgroundWidth"/></label>
          <label>目录背景尺寸 %<input type="number" min="1" v-model.number="s.tocSize"/></label>
          <label>底色不透明度 %<input type="number" min="0" max="100" v-model.number="s.opacity"/></label>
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
        <SettingSelect label="PNG 色数" v-model="s.colors" :options="colors" />
        <SettingToggle v-model="s.woff2">将子集字体转为 WOFF2</SettingToggle>
        <p class="muted" v-if="s.woff2">仅在 EPUB 内占用更小时使用 WOFF2。若阅读器无法显示所选字体，请关闭此项并重新导出。</p>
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

label:not(.toggle-option) {
  display: grid;
  gap: var(--layout-gap-3);
  min-width: 0;
}

input,
textarea {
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
  .toggle-option,
  input {
    min-height: 44px;
  }
}
</style>
