<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { chapterRules, type Book, type useTypeset } from "../composables/useTypeset";
import type { ChapterPreviewRequestJson, EngineRequestJson } from "../generated/epub_tool/v2/engine_pb";
import { restoreVolumeEdits, volumePaths, wireBook, wireChapter } from "../composables/typesetVolumes";
import SettingToggle from "./SettingToggle.vue";
import SettingSelect from "./SettingSelect.vue";
import TypesetChapterPreview from "./TypesetChapterPreview.vue";

const props = defineProps<{
  studio: ReturnType<typeof useTypeset>;
  path?: string;
  mobile: boolean;
  running: boolean;
}>();
const s = props.studio.settings;
const emit = defineEmits<{ restore: [path: string] }>();
const { drafts, profile, slot, busy, imagesByPath, legacyImages } = props.studio;
const deleting = ref("");
const splitOptions = [
  ...chapterRules.map((rule) => ({ label: rule.label, value: rule.pattern })),
  { label: "自定义正则", value: "custom" },
];
const roles = {
  cover: "封面",
  header: "章头图",
  inline: "正文插图",
  full: "全屏插图",
  toc: "目录背景",
};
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

const images = computed(() => props.path ? imagesByPath.get(props.path) ?? [] : []);
const needsRestore = computed(() => props.path && drafts.state.paths.includes(props.path) && !props.studio.hasEdit(props.path));

function removeImage(index: number) {
  if (!props.path) return;
  if (images.value.length === 1) imagesByPath.delete(props.path);
  else images.value.splice(index, 1);
}

function importLegacy() {
  if (!props.path || images.value.length) return;
  imagesByPath.set(props.path, legacyImages.value.map(image => ({ ...image })));
}

const fontOptions = computed(() => s.fonts.map(({ slot }) => ({ label: slot, value: slot })));
const book = computed(() =>
  props.path ? props.studio.books.get(props.path) : undefined,
);
const index = ref(drafts.positions.get(props.path || "") ?? 0),
  error = ref(""),
  scan = ref(""),
  find = ref(""),
  replacement = ref(""),
  regex = ref(false);
const chapter = computed(() => book.value?.chapters[index.value]);
const volumes = computed(() => book.value ? volumePaths(book.value) : []);
const currentVolume = computed(() => volumes.value[index.value] ?? "");
const previewOpen = ref(true);
const editingChapter = ref(false);
const previewArtwork = computed(() => {
  if (images.value.length || props.studio.imagesByPath.size > 0) return images.value;
  return legacyImages.value;
});
const previewRequest = computed<ChapterPreviewRequestJson | undefined>(() => {
  if (!chapter.value) return undefined;
  return {
    index: index.value,
    chapter: wireChapter(chapter.value, currentVolume.value),
    language: book.value?.languages.find(language => language.trim()),
    options: props.studio.options([]),
    artwork: previewArtwork.value,
  };
});
const chapters = computed(
  () =>
    book.value?.chapters.map((c, value) => ({
      value,
      label: value + 1 + " · " + c.title,
    })) ?? [],
);
const editor = ref<HTMLTextAreaElement>();
const selection = ref("");
const filename = (path: string) => path.split(/[\\/]/).pop();
watch(
  () => props.path,
  () => {
    index.value = drafts.positions.get(props.path || "") ?? 0;
    error.value = scan.value = selection.value = "";
  },
);
const adPattern = computed(() => profile.ads
  .filter(rule => rule.enabled && rule.pattern.trim())
  .map(rule => "(?:" + rule.pattern + ")").join("|"));
const scannedAds = ref(false);
function resetScan() {
  scannedAds.value = false;
  scan.value = "";
}
watch([() => props.path, index], ([path, position], [previousPath]) => {
  selection.value = "";
  resetScan();
  if (path && path === previousPath && book.value) {
    drafts.rememberPosition(path, book.value, position);
  }
});
watch([() => props.path, book], ([path, current], [previousPath]) => {
  resetScan();
  if (path && path === previousPath && current) drafts.save(path, current, index.value);
}, { deep: true });
watch([() => props.path, images], ([path], [previousPath]) => {
  // Switching selection must not rewrite the next book's unopened draft.
  if (path && path === previousPath) drafts.save(path, book.value, index.value);
}, { deep: true });
watch(adPattern, resetScan);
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
      protocolVersion: "PROTOCOL_VERSION_V2",
      requestId: crypto.randomUUID(),
      readBook: {
        path,
        action,
        pattern: s.pattern,
        book: wireBook(book.value),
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
    restoreVolumeEdits(result.book, book.value, action);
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
const metadata = {
  title: "书名",
  author: "作者",
  publisher: "出版社",
  isbn: "ISBN",
  date: "出版日期",
  tags: "标签（逗号分隔）",
};

async function addImage(role: string, anchor = "", chapterNumber = 0, paragraph = 1) {
  const path = props.path;
  if (!path) return;
  error.value = "";
  busy.value = true;
  try {
    await props.studio.addAsset(role, props.mobile, path, anchor, chapterNumber, paragraph);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function addIllustration() {
  let anchor = selection.value;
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
  await addImage("inline", anchor, chapterNumber, paragraph);
}
</script>

<template>
  <section class="panel content-animated-block" aria-labelledby="typeset-book">
    <div class="panel-head">
      <h2 id="typeset-book">单本编辑</h2>
      <span v-if="path && studio.hasEdit(path) && !drafts.state.error" class="queue-count" role="status">
        {{ drafts.state.pending ? "草稿保存中…" : path && drafts.state.paths.includes(path) ? "草稿已保存" : "草稿已删除" }}
      </span>
    </div>
    <fieldset class="typeset-fields typeset-book settings-stack" :disabled="busy || running" aria-labelledby="typeset-book">
      <p v-if="error" class="problem" role="alert">{{ error }}</p>
      <p v-if="drafts.state.error" class="problem" role="alert">{{ drafts.state.error }}</p>
      <div v-if="!path" class="empty-state">队列为空，暂无可编辑的书籍。</div>
      <template v-else>
        <div class="typeset-current">
          <span class="file-tag">当前</span>
          <strong>{{ filename(path) }}</strong>
        </div>
        <button v-if="studio.hasEdit(path) && drafts.state.error" class="secondary-btn" @click="drafts.save(path, book, index)">重试保存</button>
        <div class="font-advanced-options">
          <SettingSelect label="TXT 切章规则" v-model="studio.chapter.selected" :options="splitOptions" />
          <label v-if="studio.chapter.selected === 'custom'">
            自定义章节正则
            <input v-model="studio.chapter.custom" spellcheck="false" placeholder="例如 ^第[0-9]+篇，留空自动识别" />
          </label>
          <p v-if="studio.books.size" class="muted">已读取的书籍需重新切章才能应用新规则，原分卷会被清除。</p>
        </div>
        <button v-if="needsRestore" class="secondary-btn" @click="manageDraft(path)">恢复本机草稿</button>
        <button v-else-if="!book" class="secondary-btn" :disabled="!drafts.state.ready" @click="edit()">
          读取并编辑章节
        </button>
        <details v-if="drafts.state.ready && !needsRestore" :key="path">
          <summary>封面与插图（{{ images.length }} 张）</summary>
          <div class="settings-stack">
            <p class="muted">仅用于当前书籍。尺寸和默认插入位置在「批量设置」中调整。</p>
            <div v-if="legacyImages.length && !images.length" class="settings-stack font-advanced-options">
              <p class="muted">旧版保存了 {{ legacyImages.length }} 张共用图片，可导入本书后逐张调整。</p>
              <button class="secondary-btn" @click="importLegacy">导入旧版图片到本书</button>
            </div>
            <div class="actions">
              <button
                class="secondary-btn"
                v-for="(label, role) in roles"
                :key="role"
                @click="addImage(role)"
              >
                {{ role === 'cover' && images.some(img => img.role === 'cover') ? '更换封面' : '＋' + label }}
              </button>
            </div>
            <div
              class="item font-advanced-options"
              v-for="(img, i) in images"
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
                  /></label>
              </template>
            </template>
              <button class="ghost-btn" @click="removeImage(i)">移除</button>
            </div>
            <p v-if="!s.tocPageSize && images.some(img => img.role === 'toc')" class="muted">
              在「批量设置」中开启独立目录页后，目录背景才会导出。
            </p>
          </div>
        </details>
        <template v-if="book">
          <details>
            <summary>书籍信息与简介</summary>
            <div class="settings-stack">
              <div class="grid">
                <label v-for="(label, key) in metadata" :key="key"
                  >{{ label }}<input v-model="book[key]"
                /></label>
              </div>
              <label>简介<textarea v-model="book.description" rows="2" /></label>
            </div>
          </details>
          <details>
            <summary>书前与书后说明</summary>
            <div class="settings-stack">
              <label>书前说明<textarea v-model="book.frontMatter" rows="4" /></label>
              <label>书后说明<textarea v-model="book.backMatter" rows="4" /></label>
            </div>
          </details>
          <details open @toggle="previewOpen = ($event.currentTarget as HTMLDetailsElement).open">
            <summary>章节编辑与预览（共 {{ book.chapters.length }} 章）</summary>
            <div class="settings-stack">
              <SettingToggle :model-value="book.autoVolume ?? true" @update:model-value="book.autoVolume = $event">
                自动继承分卷
              </SettingToggle>
              <p class="muted">{{ book.autoVolume ? "每卷首章填写卷名，后续章节留空即可继承。" : "逐章填写卷名，留空的章节显示在目录顶层。" }}</p>
              <SettingSelect
                label="当前章节"
                v-model="index"
                :options="chapters"
              />
              <template v-if="chapter">
                <div class="grid">
                  <label
                    >分卷<input
                      v-model="chapter.volume"
                      @input="chapter.endVolume = false"
                      :placeholder="currentVolume ? '继承自上文 · ' + currentVolume : '上部 › 第一卷'" /></label
                  ><label>章名<input v-model="chapter.title" /></label>
                </div>
                <template v-if="book.autoVolume && !chapter.volume.trim()">
                  <p v-if="currentVolume" class="muted">本章继承「{{ currentVolume }}」</p>
                  <SettingToggle v-if="currentVolume || chapter.endVolume"
                    :model-value="!!chapter.endVolume" @update:model-value="chapter.endVolume = $event">
                    从本章起结束分卷
                  </SettingToggle>
                </template>
                <div class="actions" aria-label="章节显示方式">
                  <button type="button" class="secondary-btn" :aria-pressed="!editingChapter" @click="editingChapter = false">精排预览</button>
                  <button type="button" class="secondary-btn" :aria-pressed="editingChapter" @click="editingChapter = true">编辑正文</button>
                </div>
                <TypesetChapterPreview
                  v-if="!editingChapter && previewOpen && previewRequest"
                  :key="JSON.stringify([path, index])"
                  :request="previewRequest"
                  :paused="running || busy"
                />
                <template v-if="editingChapter">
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
                  ><button class="secondary-btn" @click="addIllustration()">
                    {{ s.inlineBefore ? "选段前插图" : "选段后插图" }}
                  </button>
                </div>
                </template>
                <div class="actions">
                  <button class="secondary-btn" @click="insert">插入章</button
                  ><button
                    class="secondary-btn"
                    :disabled="!index"
                    @click="remove(true)"
                  >
                    并入上一章</button
                  ><button
                    class="ghost-btn"
                    :disabled="book.chapters.length === 1"
                    @click="remove()"
                  >
                    删除本章
                  </button>
                </div>
              </template>
            </div>
          </details>
          <details>
            <summary>章节整理</summary>
            <div class="settings-stack">
              <p class="muted">重新切章将使用当前切章规则，并清除原分卷。</p>
              <div class="actions">
                <button class="secondary-btn" @click="edit('split')">重新切章</button>
                <button class="secondary-btn" @click="edit('merge')">合并相邻同名章</button>
                <button class="secondary-btn" @click="edit('normalize')">规范数字标题</button>
              </div>
            </div>
          </details>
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
                  <p class="muted">规则保存在本机，扫描和清理仅作用于当前书籍。</p>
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
      </template>
      <details v-if="drafts.state.paths.length">
        <summary>本机草稿 · {{ drafts.state.paths.length }}</summary>
        <div class="settings-stack">
          <div v-for="saved in drafts.state.paths" :key="saved" class="settings-stack">
            <span class="file-path">{{ saved }}</span>
            <div class="actions">
              <button class="secondary-btn" :disabled="studio.hasEdit(saved)" @click="manageDraft(saved)">
                {{ studio.hasEdit(saved) ? "编辑中" : "恢复到队列" }}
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
    </fieldset>
  </section>
</template>

<style scoped>
.typeset-current {
  display: flex;
  align-items: baseline;
  gap: var(--layout-gap-2);
  min-width: 0;
}

.file-tag {
  flex: none;
}

.typeset-book > details + details {
  margin-top: calc(-1 * var(--layout-gap-3));
}
</style>
