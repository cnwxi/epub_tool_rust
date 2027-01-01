<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { MetadataBook } from "../types";
import { formatOpfXml } from "../composables/formatOpfXml";
import type { QueuedFile } from "../types";

const props = defineProps<{ file: QueuedFile; running: boolean }>();
const labels: Record<string, string> = {
  "dc:title": "书名", "dc:creator": "作者", "dc:contributor": "贡献者",
  "dc:rights": "版权声明", "dc:publisher": "出版社", "dc:date": "出版日期",
  "dc:language": "语言", "dc:subject": "标签", "dc:description": "简介",
  "dc:identifier": "标识符 / ISBN", "dc:source": "来源", "dc:type": "类型",
  "dc:format": "格式", "dc:relation": "关联", "dc:coverage": "覆盖范围",
  "belongs-to-collection": "所属丛书", "collection-type": "丛书类型",
  "group-position": "丛书顺序", "title-type": "标题类型",
  "dcterms:modified": "最后修改时间", "dcterms:created": "创建时间",
  "rendition:layout": "版式", "rendition:orientation": "阅读方向",
  "rendition:spread": "跨页方式", role: "角色", cover: "封面引用", link: "关联资源",
};
const suggestedFields = Object.entries(labels).filter(([key]) => !["role", "cover", "link"].includes(key));
const suggested = ref("dc:rights");
const roles = new Map([["aut", "作者"], ["trl", "译者"], ["edt", "编辑"], ["ill", "插画师"]]);
const metadata = computed(() => props.file.metadata);


const primaryIndex = computed(() => {
  const root = new DOMParser().parseFromString(metadata.value.opfXml, "application/xml").documentElement;
  const meta = [...root.children].find(node => node.localName === "metadata");
  if (!meta) return -1;
  const nodes = [...meta.children];
  const ids = nodes.filter(node => node.namespaceURI === "http://purl.org/dc/elements/1.1/"
    && node.localName === "identifier");
  return nodes.indexOf(ids.find(node => node.getAttribute("id") === root.getAttribute("unique-identifier"))
    ?? ids.find(node => node.getAttribute("id") === "duokan-book-id") ?? ids[0]);
});
const primary = computed(() => metadata.value.metadataEntries[primaryIndex.value]);
const xmlBlocked = computed(() => metadata.value.source === "fields" && !!(metadata.value.pending || metadata.value.xmlError));
const fieldsBlocked = computed(() => metadata.value.source === "xml" && !!(metadata.value.pending || metadata.value.xmlError));

// Keep requests attached to the queued file, even when the user switches books.
async function sync(source: "xml" | "fields") {
  const file = props.file;
  const state = file.metadata;
  const revision = ++state.revision;
  state.source = source;
  state.pending = true;
  state.xmlError = "";
  await new Promise(resolve => setTimeout(resolve, 100));
  if (revision !== state.revision) return;
  try {
    const { opfXml, metadataXml, metadataEntries, duokanEnabled, duokanBookId } = state;
    const book = source === "xml" ? { opfXml: state.xmlDraft } : {
      opfXml, metadataXml, metadataEntries, duokanEnabled, duokanBookId,
    };
    const response = await invoke<{ book: MetadataBook }>("read_book", {
      request: { protocolVersion: "PROTOCOL_VERSION_V2", requestId: crypto.randomUUID(),
        readBook: { action: source === "xml" ? "parse_opf" : "preview_opf", book } },
    });
    if (revision !== state.revision) return;
    file.metadata = {
      ...state,
      ...response.book,
      originalOpfXml: state.originalOpfXml,
      opfXml: response.book.opfXml,
      xmlDraft: source === "xml" ? state.xmlDraft : formatOpfXml(response.book.opfXml),
      duokanEnabled: source === "fields" ? state.duokanEnabled : response.book.duokanEnabled,
      duokanBookId: source === "fields" ? state.duokanBookId : response.book.duokanBookId,
      pending: false,
      source: "sync",
    };
    file.originalEntryCount = response.book.metadataEntries.length;
    await nextTick();
    if (file.metadata.revision === revision) file.metadata.source = "fields";
  } catch (error) {
    if (revision === state.revision) state.xmlError = String(error);
  } finally {
    if (revision === state.revision) state.pending = false;
  }
}

watch(() => [metadata.value.metadataEntries, metadata.value.duokanEnabled,
  metadata.value.duokanBookId] as const, () => {
  if (metadata.value.source === "fields") void sync("fields");
}, { deep: true });
function add(key: string) {
  metadata.value.metadataEntries.push({ key, value: "", attributes: "", locked: false, removed: false });
}
function remove(index: number) {
  const entries = metadata.value.metadataEntries;
  if (index >= props.file.originalEntryCount) entries.splice(index, 1);
  else entries[index].removed = !entries[index].removed;
}
</script>

<template>
  <fieldset class="entries" :disabled="running || fieldsBlocked">
    <legend>全部元数据（{{ file.metadata.metadataEntries.filter(item => !item.removed).length }}）</legend>
    <p v-if="file.metadata.pending" aria-live="polite">正在同步 OPF XML…</p>
    <details v-if="file.metadata.opfXml" class="opf-editor">
      <summary>查看并编辑完整 OPF XML</summary>
      <textarea v-model="file.metadata.xmlDraft" aria-label="完整 OPF XML" rows="18"
        spellcheck="false" @input="sync('xml')" />
      <small v-if="file.metadata.xmlError" class="xml-error">{{ file.metadata.xmlError }}</small>
      <button v-if="file.metadata.xmlError" class="ghost-btn" type="button" @click="file.metadata.xmlDraft = file.metadata.opfXml">恢复上次有效 OPF</button>
      <small v-else-if="!file.metadata.pending">有效 XML。这里和上方字段会互相同步。</small>
    </details>
    <section class="duokan">
      <label class="duokan-toggle">
        <input v-model="file.metadata.duokanEnabled" type="checkbox" />
        <strong>应用多看元数据规则</strong>
      </label>
      <p>设置多看主标识符并启用 DK-SONGTI 正文字体替换声明。不会修改 CSS。</p>
      <label class="duokan-id">
        <span>书籍 ID</span>
        <input v-model="file.metadata.duokanBookId" :disabled="!file.metadata.duokanEnabled || primaryIndex < 0"
          placeholder="沿用原书唯一标识符" />

      </label>
      <small v-if="primaryIndex < 0">OPF 没有 dc:identifier，可在完整 XML 中添加。</small>
    </section>
    <div v-for="(field, index) in file.metadata.metadataEntries" :key="index" class="entry">
      <div class="heading">
        <label :for="'entry-' + index">
          <strong v-if="Object.prototype.hasOwnProperty.call(labels, field.key)">{{ labels[field.key] }} </strong>
          <code>{{ field.key || "自定义字段" }}</code>
          <span v-if="field.locked"> · 只读</span>
          <span v-if="field.removed"> · 待移除</span>
        </label>
        <button v-if="index >= file.originalEntryCount || (!field.locked && field.key !== 'dcterms:modified'
          && /(?:^|\s)(property|name)=/.test(field.attributes) && !/(?:^|\s)id=/.test(field.attributes))"
          class="ghost-btn" type="button" @click="remove(index)">{{ field.removed ? "撤销移除" : "移除" }}</button>
      </div>
      <code v-if="field.attributes" class="attributes">{{ field.attributes }}</code>
      <small v-if="field.key === 'role' && field.attributes.includes('marc:relators') && roles.has(field.value)">
        {{ field.value }} 表示{{ roles.get(field.value) }}，refines 指向对应的人员条目。
      </small>
      <input v-if="index >= file.originalEntryCount" v-model="field.key" aria-label="字段名" placeholder="字段名" />
      <textarea v-if="['dc:description', 'dc:rights'].includes(field.key) || field.value.includes('\n')"
        :id="'entry-' + index" v-model="field.value" :readonly="field.locked || field.removed" rows="3" />
      <input v-else :id="'entry-' + index" v-model="field.value" :readonly="field.locked || field.removed"
        :placeholder="field.locked ? '详见原始 XML' : '字段内容'" />
    </div>
    <div class="heading">
      <strong>新增元数据</strong>
      <button class="ghost-btn" :disabled="fieldsBlocked" type="button" @click="add('')">＋ 自定义字段</button>
    </div>
    <div class="actions">
      <select v-model="suggested" aria-label="常见元数据字段">
        <option v-for="([key, label]) in suggestedFields" :key="key" :value="key">
          {{ label }}（{{ key }}）
        </option>
      </select>
      <button class="secondary-btn" :disabled="fieldsBlocked" type="button" @click="add(suggested)">添加常见字段</button>
    </div>
  </fieldset>
</template>

<style scoped>
.entries, .entry { display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; gap: 8px; }
.entries { container-type: inline-size; border: 0; padding: 0; margin: 18px 0 0; }
.duokan { display: grid; gap: 8px; padding: 12px; border: 1px solid var(--border-control); border-radius: var(--layout-radius-sm); }
.duokan-toggle, .duokan-id { display: flex; align-items: center; gap: 8px; }
.duokan-toggle input { width: auto; }
.duokan-id span { flex: 0 0 auto; }
.duokan p { margin: 0; color: var(--text-secondary); font-size: 13px; }
.opf-editor { display: grid; gap: 8px; }
.opf-editor textarea { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }
.xml-error { color: var(--danger, #b42318); }
legend { font-weight: 600; padding: 0; margin-bottom: 8px; }
summary { cursor: pointer; font-size: 13px; color: var(--accent-dark); }
pre { white-space: pre-wrap; max-height: 260px; overflow: auto; }
.entry { border-top: 1px solid var(--border-control); padding-block: 10px; }
.heading { display: flex; align-items: center; justify-content: space-between; gap: 8px; flex-wrap: wrap; }
.heading button { padding: 4px 8px; }
label, code, pre { overflow-wrap: anywhere; }
code, small { color: var(--text-secondary); font-size: 12px; }
input, textarea, select {
  width: 100%; min-width: 0; padding: 8px 10px; font: inherit;
  background: var(--surface-panel); color: var(--text-primary);
  border: 1px solid var(--border-control); border-radius: var(--layout-radius-sm);
}
textarea { resize: vertical; }
.actions { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 8px; }
@container (max-width: 390px) { .actions { grid-template-columns: minmax(0, 1fr); } }
</style>
