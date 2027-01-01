<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import SettingToggle from "./SettingToggle.vue";
import SettingSelect from "./SettingSelect.vue";
import TypesetSection from "./TypesetSection.vue";
import { formatOpfXml } from "../composables/formatOpfXml";
import type { MetadataBook, QueuedFile } from "../types";

const props = defineProps<{ file: QueuedFile }>();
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
const suggested = ref("dc:title");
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
      originalOpfXml: state.originalOpfXml, opfXml, metadataXml, metadataEntries, duokanEnabled, duokanBookId,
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
      duokanBookId: source === "fields" && state.duokanEnabled ? state.duokanBookId : response.book.duokanBookId,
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

const showXml = ref(fieldsBlocked.value);
const showAttributes = ref(false);
const customKey = ref("");
const newValue = ref("");
const newKey = computed(() => suggested.value || customKey.value.trim());
const options = [
  ...suggestedFields.map(([value, label]) => ({ value, label: label + " · " + value })),
  { value: "", label: "自定义字段" },
];
const groups = [
  { label: "基本信息与简介", icon: "metadata", keys: ["dc:title", "dc:creator", "dc:language", "dc:subject", "dc:description"] },
  { label: "出版与标识", icon: "file", keys: ["dc:publisher", "dc:date", "dc:identifier", "dc:contributor", "dc:rights", "dc:source", "belongs-to-collection", "collection-type", "group-position"] },
  { label: "其他元数据", icon: "settings", keys: [] },
];

// Keep OPF indices for edits even when the form displays fields in a different order.
const sections = computed(() => {
  const rows = metadata.value.metadataEntries.map((field, index) => ({ field, index }));
  return groups.map(group => ({
    ...group,
    rows: group.keys.length
      ? group.keys.flatMap(key => rows.filter(row => row.field.key === key))
      : rows.filter(row => !groups.some(item => item.keys.includes(row.field.key))),
  })).filter(group => group.rows.length);
});

function fieldLabel(key: string) {
  return Object.prototype.hasOwnProperty.call(labels, key) ? labels[key] : key;
}

function canRemove(field: MetadataBook["metadataEntries"][number], index: number) {
  return index >= props.file.originalEntryCount || (!field.locked && field.key !== "dcterms:modified"
    && /(?:^|\s)(property|name)=/.test(field.attributes) && !/(?:^|\s)id=/.test(field.attributes));
}

async function add() {
  if (!newKey.value || !newValue.value.trim()) return;
  const index = metadata.value.metadataEntries.push({
    key: newKey.value, value: newValue.value, attributes: "", locked: false, removed: false,
  }) - 1;
  newValue.value = "";
  customKey.value = "";
  await nextTick();
  const input = document.getElementById("entry-" + index);
  const section = input?.closest("details");
  if (section) section.open = true;
  input?.focus({ preventScroll: true });
  input?.scrollIntoView({ block: "center" });
}

function remove(index: number) {
  const entries = metadata.value.metadataEntries;
  if (index >= props.file.originalEntryCount) entries.splice(index, 1);
  else entries[index].removed = !entries[index].removed;
}

function restoreXml() {
  metadata.value.xmlDraft = formatOpfXml(metadata.value.opfXml);
  void sync("xml");
}
</script>

<template>
  <div class="segmented-control typeset-modes" role="group" aria-label="元数据编辑方式">
    <button type="button" :aria-pressed="!showXml" :disabled="fieldsBlocked" @click="showXml = false">字段编辑</button>
    <button type="button" :aria-pressed="showXml" :disabled="xmlBlocked" @click="showXml = true">OPF XML</button>
  </div>
  <p v-if="metadata.xmlError" class="problem" role="alert">{{ metadata.xmlError }}</p>
  <div v-show="showXml" class="typeset-menu-group">
    <div class="typeset-card-head">
      <strong>完整 OPF XML</strong>
      <button v-if="metadata.xmlError" class="ghost-btn" type="button" @click="restoreXml">恢复上次有效 OPF</button>
    </div>
    <textarea v-model="metadata.xmlDraft" class="xml" aria-label="完整 OPF XML" rows="18"
      spellcheck="false" autocapitalize="off" @input="sync('xml')" />
    <small>修改通过校验后会同步到字段编辑。校验失败时，请修正或恢复后再开始处理。</small>
  </div>
  <div v-show="!showXml" class="typeset-menu-group">
    <div class="toolbar">
      <p class="typeset-menu-label">书籍信息</p>
      <SettingToggle v-model="showAttributes">显示字段名与属性</SettingToggle>
    </div>
    <TypesetSection v-for="(section, i) in sections" :key="section.label"
      :label="section.label" :icon="section.icon" :open="i === 0" :value="section.rows.length + ' 项'">
      <div class="entry-grid">
        <div v-for="{ field, index } in section.rows" :key="index" class="entry"
          :class="{ wide: ['dc:description', 'dc:rights', 'dc:identifier'].includes(field.key) || field.value.includes('\n') }">
          <div class="entry-head">
            <label :for="'entry-' + index">
              {{ fieldLabel(field.key) }}{{ field.locked ? " · 只读" : field.removed ? " · 待移除" : "" }}
            </label>
            <button v-if="canRemove(field, index)" class="ghost-btn" type="button"
              @click="remove(index)">{{ field.removed ? "撤销移除" : "移除" }}</button>
          </div>
          <code v-if="showAttributes">{{ field.key }} {{ field.attributes }}</code>
          <small v-if="field.key === 'role' && field.attributes.includes('marc:relators') && roles.has(field.value)">
            {{ field.value }} 表示{{ roles.get(field.value) }}，refines 指向对应的人员条目。
          </small>
          <label v-if="metadata.xmlError && index >= file.originalEntryCount">字段名<input v-model="field.key" /></label>
          <textarea v-if="['dc:description', 'dc:rights'].includes(field.key) || field.value.includes('\n')"
            :id="'entry-' + index" v-model="field.value" :readonly="field.locked || field.removed" rows="3" />
          <input v-else :id="'entry-' + index" v-model="field.value" :readonly="field.locked || field.removed"
            :placeholder="field.locked ? '详见 OPF XML' : '字段内容'" />
        </div>
      </div>
    </TypesetSection>
    <TypesetSection label="新增字段" icon="plus">
      <SettingSelect v-model="suggested" label="字段类型" :options="options" />
      <label v-if="!suggested">自定义字段名<input v-model="customKey" placeholder="例如 schema:genre" /></label>
      <label>字段内容<textarea v-model="newValue" rows="2" /></label>
      <button class="secondary-btn" type="button" :disabled="!newKey || !newValue.trim()" @click="add">添加字段</button>
    </TypesetSection>
    <p class="typeset-menu-label advanced">阅读器设置</p>
    <TypesetSection label="多看元数据规则" icon="tools" :value="metadata.duokanEnabled ? '已开启' : '已关闭'">
      <SettingToggle v-model="metadata.duokanEnabled">应用多看元数据规则</SettingToggle>
      <small>开启后设置多看主标识符和 DK-SONGTI 正文字体声明。关闭后移除这两项规则，保留其他标识符和 CSS。</small>
      <template v-if="metadata.duokanEnabled">
        <label v-if="primaryIndex >= 0">书籍 ID<input v-model="metadata.duokanBookId" placeholder="沿用原书唯一标识符" /></label>
        <small v-else>请先在 OPF XML 中添加 dc:identifier。</small>
      </template>
    </TypesetSection>
  </div>
</template>

<style scoped>
.toolbar, .entry-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--layout-gap-2);
}
.advanced { margin-top: var(--layout-gap-3); }
.entry-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: var(--layout-gap-4);
}
@container (min-width: 490px) {
  .entry-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .entry:only-child { grid-column: 1 / -1; }
}
.entry { display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; align-content: start; }
.wide { grid-column: 1 / -1; }
.entry-head button { padding: 4px 8px; font-size: 12px; }
.entry :is(input, textarea):read-only { background: var(--surface-track); color: var(--text-secondary); }
label, code, .problem { overflow-wrap: anywhere; }
code, small { color: var(--text-secondary); font-size: 12px; line-height: 1.6; }
.typeset-menu-group .xml { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12.5px; }
</style>
