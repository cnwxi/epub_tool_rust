<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { chapterRules, type Artwork, type Book, type useTypeset } from "../composables/useTypeset";
import type { ChapterPreviewRequestJson, EngineRequestJson } from "../generated/epub_tool/v2/engine_pb";
import { isImagePage, restoreVolumeEdits, volumePaths, wireBook, wireChapter } from "../composables/typesetVolumes";
import TypesetSection from "./TypesetSection.vue";
import SettingToggle from "./SettingToggle.vue";
import SettingSelect from "./SettingSelect.vue";
import TypesetChapterPreview from "./TypesetChapterPreview.vue";
import TypesetImageLibrary from "./TypesetImageLibrary.vue";
import TypesetCover from "./TypesetCover.vue";

const props = defineProps<{
  studio: ReturnType<typeof useTypeset>;
  path?: string;
  mobile: boolean;
  running: boolean;
}>();
const s = props.studio.settings;
const emit = defineEmits<{ restore: [path: string] }>();
const { drafts, profile, slot, busy, imagesByPath, removedCovers } = props.studio;
const deleting = ref("");
const splitOptions = [
  ...chapterRules.map((rule) => ({ label: rule.label, value: rule.pattern })),
  { label: "自定义正则", value: "custom" },
];
const roles = {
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
const cover = computed(() => images.value.find(image => image.role === "cover"));
const illustrations = computed(() => images.value.filter(image => image.role !== "cover"));
const needsRestore = computed(() => props.path && drafts.state.paths.includes(props.path) && !drafts.positions.has(props.path) && !props.studio.hasEdit(props.path));
const canEditImages = computed(() => drafts.state.ready && !needsRestore.value);

const removedCover = computed(() => !!props.path && removedCovers.has(props.path));
function resetCover(remove: boolean) {
  if (!props.path) return;
  if (cover.value) removeImage(cover.value);
  if (remove && /\.epub$/i.test(props.path)) removedCovers.add(props.path);
  else removedCovers.delete(props.path);
}

function removeImage(image: Artwork) {
  if (!props.path) return;
  const index = images.value.indexOf(image);
  if (index < 0) return;
  if (images.value.length === 1) imagesByPath.delete(props.path);
  else images.value.splice(index, 1);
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
const imagePage = computed(() => isImagePage(chapter.value?.text ?? ""));
const volumes = computed(() => book.value ? volumePaths(book.value) : []);
const currentVolume = computed(() => volumes.value[index.value] ?? "");
const previewOpen = ref(true);
const editingChapter = ref(false);
const previewRequest = computed<ChapterPreviewRequestJson | undefined>(() => {
  if (!chapter.value) return undefined;
  return {
    sourcePath: props.path,
    index: index.value,
    chapter: wireChapter(chapter.value, currentVolume.value),
    language: book.value?.languages.find(language => language.trim()),
    options: props.studio.options([]),
    artwork: images.value,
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
watch([() => props.path, images, removedCover], ([path], [previousPath]) => {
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
    error.value = "请避开已有的字体、插图或脚注标记，再选择正文。";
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

const useLibrary = ref(false);
const picker = ref<{ role: string; anchor: string; chapterNumber: number; paragraph: number }>();
watch(() => props.path, () => {
  picker.value = undefined;
  useLibrary.value = false;
});
function chooseSource(key: string, name: string) {
  if (!props.path || !picker.value) return;
  const { role, anchor, chapterNumber, paragraph } = picker.value;
  props.studio.addImage(props.path, role, name, key, anchor, chapterNumber, paragraph);
  picker.value = undefined;
}

async function addImage(role: string, anchor = "", chapterNumber = 0, paragraph = 1, fromLibrary = useLibrary.value) {
  const path = props.path;
  if (!path) return;
  error.value = "";
  if (role !== "cover" && fromLibrary) {
    picker.value = { role, anchor, chapterNumber, paragraph };
    return;
  }
  busy.value = true;
  try {
    await props.studio.addAsset(role, props.mobile, path, anchor, chapterNumber, paragraph);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function addIllustration(fromLibrary = false) {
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
  await addImage("inline", anchor, chapterNumber, paragraph, fromLibrary);
}
</script>

<template>
  <section class="panel content-animated-block" aria-labelledby="typeset-book">
    <TypesetImageLibrary v-if="path && picker" :path="path" :label="roles[picker.role as keyof typeof roles]"
      @close="picker = undefined" @choose="chooseSource" />
    <div class="panel-head typeset-head">
      <div>
        <h2 id="typeset-book">单本编辑</h2>
      </div>
      <span v-if="path && studio.hasEdit(path) && !drafts.state.error" class="status-tag" role="status">
        {{ drafts.state.pending ? "草稿保存中…" : path && drafts.state.paths.includes(path) ? "草稿已保存" : "草稿已删除" }}
      </span>
    </div>
    <fieldset class="typeset-fields typeset-book" :disabled="busy || running" aria-labelledby="typeset-book">
      <p v-if="error" class="problem" role="alert">{{ error }}</p>
      <p v-if="drafts.state.error" class="problem" role="alert">{{ drafts.state.error }}</p>
      <div v-if="!path" class="empty-state">未选择书籍</div>
      <template v-else>
        <div class="typeset-current">
          <span class="status-tag current">当前</span>
          <strong>{{ filename(path) }}</strong>
        </div>
        <button v-if="studio.hasEdit(path) && drafts.state.error" class="secondary-btn" @click="drafts.save(path, book, index)">重试保存</button>
        <TypesetSection
          :key="path"
          label="切章与整理" icon="queue"
          :value="book ? book.chapters.length + ' 章' : '未读取'"
        >
          <h3 class="group-title">切章规则</h3>
          <SettingSelect label="TXT 章节识别方式" v-model="studio.chapter.selected" :options="splitOptions" />
          <label v-if="studio.chapter.selected === 'custom'">
            自定义章节正则
            <input v-model="studio.chapter.custom" spellcheck="false" placeholder="例如 ^第[0-9]+篇，留空自动识别" />
          </label>
          <button v-if="needsRestore" class="secondary-btn" @click="manageDraft(path)">恢复本机草稿</button>
          <button v-else-if="!book" class="secondary-btn" :disabled="!drafts.state.ready" @click="edit()">
            读取并编辑章节
          </button>
          <template v-else>
            <h3 class="group-title">章节整理</h3>
            <p class="muted">更改规则后，请重新切章。重新切章会清除原分卷。</p>
            <div class="actions">
              <button class="secondary-btn" @click="edit('split')">重新切章</button>
              <button class="secondary-btn" @click="edit('merge')">合并相邻同名章</button>
              <button class="secondary-btn" @click="edit('normalize')">规范数字标题</button>
            </div>
          </template>
        </TypesetSection>
        <div v-if="book || canEditImages" class="typeset-menu-group">
          <p class="typeset-menu-label">书籍信息</p>
          <TypesetSection v-if="book" label="基本信息与简介" icon="metadata">
            <div class="grid">
              <label v-for="(label, key) in metadata" :key="key"
                >{{ label }}<input v-model="book[key]"
              /></label>
            </div>
            <label>简介<textarea v-model="book.description" rows="2" /></label>
          </TypesetSection>
          <TypesetCover
            v-if="canEditImages" :key="path" :cover="cover" :path="path" :removed="removedCover"
            @choose="addImage('cover')" @remove="resetCover(true)" @restore="resetCover(false)"
          />
          <TypesetSection v-if="book" label="书前与书后说明" icon="file">
            <label>书前说明<textarea v-model="book.frontMatter" rows="4" /></label>
            <label>书后说明<textarea v-model="book.backMatter" rows="4" /></label>
          </TypesetSection>
        </div>
        <div v-if="book || canEditImages" class="typeset-menu-group">
          <p class="typeset-menu-label">章节与正文</p>
          <TypesetSection
            label="插图与背景" icon="image" :value="illustrations.length + ' 张手动配图'"
            v-if="canEditImages" :key="path"
          >
            <div v-if="/\.epub$/i.test(path)" class="segmented-control typeset-modes" role="group" aria-label="图片来源">
              <button :aria-pressed="!useLibrary" @click="useLibrary = false">本地图片</button>
              <button :aria-pressed="useLibrary" @click="useLibrary = true">原书素材库</button>
            </div>
            <p class="muted">{{ useLibrary ? '选择下方用途，再从原书中挑选图片。' : '图片尺寸和默认插入位置可在「批量设置」中调整。' }}</p>
            <div class="actions">
              <button
                class="secondary-btn"
                v-for="(label, role) in roles"
                :key="role"
                @click="addImage(role)"
              >
                ＋{{ label }}
              </button>
            </div>
            <div
              class="typeset-card"
              v-for="(img, i) in illustrations"
              :key="i"
            >
              <div class="typeset-card-head">
                <strong>{{ roles[img.role as keyof typeof roles] }} · {{ img.sourceKey ? "原书 · " : "" }}{{ filename(img.path) }}</strong>
                <button class="ghost-btn" @click="removeImage(img)">移除</button>
              </div>
              <div v-if="img.role !== 'toc'" class="grid">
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
              </div>
            </div>
            <p v-if="!s.tocPageSize && illustrations.some(img => img.role === 'toc')" class="muted">
              在「批量设置」中开启独立目录页后，目录背景才会导出。
            </p>
          </TypesetSection>
          <TypesetSection
            v-if="book"
            label="章节编辑与预览" icon="typeset" :value="book.chapters.length + ' 章'"
            open @toggle="previewOpen = ($event.currentTarget as HTMLDetailsElement).open"
          >
            <h3 class="group-title">分卷与章节</h3>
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
              <h3 class="group-title">正文</h3>
              <p v-if="imagePage" class="muted">纯图片页保留原图，不添加章名和配图。</p>
              <div v-else class="segmented-control typeset-modes" role="group" aria-label="章节显示方式">
                <button type="button" :aria-pressed="!editingChapter" @click="editingChapter = false">简排预览</button>
                <button type="button" :aria-pressed="editingChapter" @click="editingChapter = true">编辑正文</button>
              </div>
              <TypesetChapterPreview
                v-if="(!editingChapter || imagePage) && previewOpen && previewRequest"
                :key="JSON.stringify([path, index])"
                :request="previewRequest"
                :paused="running || busy"
              />
              <template v-if="editingChapter && !imagePage">
                <textarea aria-label="正文"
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
                  <button v-if="/\.epub$/i.test(path)" class="secondary-btn" @click="addIllustration(true)">从原书选图</button>
                </div>
              </template>
              <h3 class="group-title">章节操作</h3>
              <div class="actions">
                <button class="secondary-btn" @click="insert">插入章</button
                ><button
                  class="secondary-btn"
                  :disabled="!index"
                  @click="remove(true)"
                >
                  并入上一章</button
                ><button
                  class="ghost-btn danger-action"
                  :disabled="book.chapters.length === 1"
                  @click="remove()"
                >
                  删除本章
                </button>
              </div>
            </template>
          </TypesetSection>
          <TypesetSection v-if="book" label="全文替换与广告清理" icon="search">
            <h3 class="group-title">查找与替换</h3>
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
            <TypesetSection :level="2" label="广告规则" :value="profile.ads.length + ' 条'">
              <p class="muted">规则保存在本机，扫描和清理仅作用于当前书籍。</p>
              <div class="typeset-card" v-for="(rule, i) in profile.ads" :key="i">
                <div class="typeset-card-head">
                  <SettingToggle v-model="rule.enabled">启用广告规则 {{ i + 1 }}</SettingToggle>
                  <button class="ghost-btn" @click="profile.ads.splice(i, 1)">移除</button>
                </div>
                <div class="grid">
                  <label>规则名称<input v-model="rule.name" /></label>
                  <label>广告正则<input v-model="rule.pattern" spellcheck="false" /></label>
                </div>
              </div>
              <div class="actions">
                <button class="secondary-btn" @click="profile.ads.push({ name: '自定义', pattern: '', enabled: true })">新增规则</button>
                <button class="secondary-btn" :disabled="!adPattern" @click="edit('scan', true)">扫描广告</button>
              </div>
            </TypesetSection>
            <textarea
              v-if="scan"
              :value="scan"
              rows="5"
              aria-label="匹配结果"
              readonly
            />
            <button v-if="scannedAds" class="secondary-btn" @click="edit('clean_ads', true)">删除匹配的正文行</button>
          </TypesetSection>
        </div>
      </template>
      <div v-if="drafts.state.paths.length" class="typeset-menu-group">
        <p class="typeset-menu-label">本机记录</p>
        <TypesetSection label="本机草稿" icon="folder" :value="drafts.state.paths.length + ' 本'">
          <div v-for="saved in drafts.state.paths" :key="saved" class="typeset-card draft-card">
            <span class="file-path">{{ saved }}</span>
            <div class="actions">
              <button class="secondary-btn" :disabled="studio.hasEdit(saved)" @click="manageDraft(saved)">
                {{ studio.hasEdit(saved) ? "编辑中" : "恢复到队列" }}
              </button>
              <button v-if="deleting !== saved" class="ghost-btn" @click="deleting = saved">删除草稿</button>
              <template v-else>
                <button class="ghost-btn danger-action" @click="manageDraft(saved, true)">确认删除</button>
                <button class="ghost-btn" @click="deleting = ''">取消</button>
              </template>
            </div>
          </div>
        </TypesetSection>
      </div>
    </fieldset>
  </section>
</template>

<style scoped>
.typeset-current {
  display: flex;
  align-items: center;
  gap: var(--layout-gap-2);
  min-width: 0;
  padding: var(--layout-gap-2) var(--layout-pad-md);
  border: 1px solid var(--border-subtle);
  border-radius: var(--layout-radius-md);
  background: var(--surface-muted);
}

.typeset-current strong {
  min-width: 0;
  font-size: 13.5px;
  font-weight: 600;
}

.draft-card .file-path {
  font-size: 12px;
}

.status-tag {
  flex: none;
}
</style>
