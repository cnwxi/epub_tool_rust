<script setup lang="ts">
import { computed, ref } from "vue";
import type { useTypeset } from "../composables/useTypeset";
import SettingSlider from "./SettingSlider.vue";
import TypesetSection from "./TypesetSection.vue";
import SettingToggle from "./SettingToggle.vue";
import SettingSelect from "./SettingSelect.vue";
import viewIcon from "../../../epub_tool_core/src/backend/typeset/icons/查看.png?inline";
import boatIcon from "../../../epub_tool_core/src/backend/typeset/icons/船.png?inline";
import bookIcon from "../../../epub_tool_core/src/backend/typeset/icons/书.png?inline";
import treeIcon from "../../../epub_tool_core/src/backend/typeset/icons/树.png?inline";
import leafIcon from "../../../epub_tool_core/src/backend/typeset/icons/树叶.png?inline";
import dataIcon from "../../../epub_tool_core/src/backend/typeset/icons/数据.png?inline";
import birdIcon from "../../../epub_tool_core/src/backend/typeset/icons/小鸟.png?inline";
import musicIcon from "../../../epub_tool_core/src/backend/typeset/icons/音符.png?inline";

const props = defineProps<{
  studio: ReturnType<typeof useTypeset>;
  mobile: boolean;
  running: boolean;
}>();
const s = props.studio.settings;
const { slot, busy, profile } = props.studio;
const error = ref("");
const presetName = ref("");
const selectedPreset = ref("");
const presetStatus = ref("");
const { entries: savedPresets, error: presetError } = props.studio.presets;
const savedPresetOptions = computed(() => savedPresets.value.map(({ name }) => ({ value: name, label: name })));
const hasSelectedPreset = computed(() => savedPresets.value.some(preset => preset.name === selectedPreset.value));

function managePreset(action: "save" | "apply" | "update" | "remove") {
  presetStatus.value = "";
  const presets = props.studio.presets;
  const name = action === "save" ? presetName.value.trim() : selectedPreset.value;
  if (action === "save" && presets.save(name)) {
    presetName.value = "";
    selectedPreset.value = name;
    presetStatus.value = "已保存简排预设。";
  } else if (action === "apply" && presets.apply(name)) {
    presetStatus.value = "已应用简排预设。";
  } else if (action === "update" && presets.save(name, true)) {
    presetStatus.value = "已更新简排预设。";
  } else if (action === "remove" && presets.remove(name)) {
    selectedPreset.value = "";
    presetStatus.value = "已删除简排预设。";
  }
}
const filename = (path: string) => path.split(/[\\/]/).pop();
const names = (values: string[]) =>
  values.map((value) => ({ value, label: value }));
const fontOptions = computed(() => names(s.fonts.map((f) => f.slot)));
const optionalFonts = computed(() => [{value:"", label:"跟随正文"}, ...fontOptions.value]);
const initialPositions = [
  { value: "dropped", label: "下沉" },
  { value: "raised", label: "上浮" },
];
const slots = computed(() =>
  names([
    ...new Set(["body", "title", "toc", "dlg", ...s.fonts.map((f) => f.slot)]),
  ]),
);
const noteOptions = [
  { value: "", label: "文字编号" },
  ...Object.entries({
    查看: viewIcon,
    船: boatIcon,
    书: bookIcon,
    树: treeIcon,
    树叶: leafIcon,
    数据: dataIcon,
    小鸟: birdIcon,
    音符: musicIcon,
  }).map(([value, icon]) => ({ value, label: value, icon })),
];
const colors = [0, 256, 128, 64].map((value) => ({
  value,
  label: value ? String(value) : "原色",
}));
const presets = {
  中文引号: "“[^”]+”|「[^」]+」|『[^』]+』",
  英文引号: `"[^"]+"|'[^']+'`,
  括号: "（[^）]+）|【[^】]+】",
  作者有话说: "^作者有话说",
  自定义: "",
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

async function addFont() {
  error.value = "";
  try {
    await props.studio.addFont(props.mobile);
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <section class="panel content-animated-block" aria-labelledby="typeset-settings">
    <div class="panel-head typeset-head">
      <div>
        <h2 id="typeset-settings">批量设置</h2>
      </div>
    </div>
    <fieldset class="typeset-fields typeset-settings" :disabled="busy || running" aria-labelledby="typeset-settings">
      <p v-if="error" class="problem" role="alert">{{ error }}</p>
      <p v-if="profile.error" class="problem" role="alert">{{ profile.error }}</p>
      <div class="typeset-menu-group">
        <p class="typeset-menu-label">排版与字体</p>
        <TypesetSection label="简排预设" icon="tools" :value="savedPresets.length + ' 个'">
          <p class="muted">在本机保存版式、字体、插图样式和压缩设置。</p>
          <div class="actions field-action">
            <label>新预设名称<input v-model="presetName" maxlength="80" @keyup.enter="managePreset('save')" /></label>
            <button type="button" class="secondary-btn" :disabled="!presetName.trim()" @click="managePreset('save')">保存为新预设</button>
          </div>
          <template v-if="savedPresets.length">
            <SettingSelect label="已保存的预设" v-model="selectedPreset" :options="savedPresetOptions" />
            <div class="actions">
              <button type="button" class="secondary-btn" :disabled="!hasSelectedPreset" @click="managePreset('apply')">应用预设</button>
              <button type="button" class="secondary-btn" :disabled="!hasSelectedPreset" @click="managePreset('update')">用当前设置更新</button>
              <button type="button" class="ghost-btn danger-action" :disabled="!hasSelectedPreset" @click="managePreset('remove')">删除预设</button>
            </div>
          </template>
          <p v-if="presetError" class="problem" role="alert">{{ presetError }}</p>
          <p v-if="presetStatus" class="muted" role="status">{{ presetStatus }}</p>
        </TypesetSection>
        <TypesetSection label="阅读版式与 CSS" icon="typeset" :value="s.line + ' 倍行高'">
          <h3 class="group-title">页面与行距</h3>
          <div class="grid layout-fields">
            <label v-for="(label, key) in layout" :key="key"
              >{{ label
              }}<input type="number" min="0" step="0.1" v-model.number="s[key]"
            /></label>
            <label>章标题字号 em<input type="number" min="0.1" step="0.01" v-model.number="s.titleSize" /></label>
          </div>
          <h3 class="group-title">章标题与首字</h3>
          <div class="layout-toggles">
            <SettingToggle v-model="s.titleBold">章标题加粗</SettingToggle>
            <SettingToggle v-model="s.drop">首字放大</SettingToggle>
            <SettingToggle v-if="s.drop" v-model="s.dropKeepIndent">保留首行缩进</SettingToggle>
          </div>
          <div class="grid layout-fields" v-if="s.drop">
            <SettingSelect label="首字位置" v-model="s.initialPosition" :options="initialPositions" />
            <label>首字字号 em<input type="number" min="1" step="0.1" v-model.number="s.dropSize"/></label>
            <SettingSelect label="首字字体" v-model="s.dropSlot" :options="optionalFonts"/>
            <label>首字颜色<input v-model="s.dropColor" placeholder="跟随正文"/></label>
          </div>
          <h3 class="group-title">自定义 CSS</h3>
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
        </TypesetSection>
        <TypesetSection label="字体、文字规则与脚注" icon="type" :value="s.fonts.length ? s.fonts.length + ' 款字体' : '默认字体'">
          <p class="muted">字体槽可自定义。默认用 body 表示正文，title 表示章名，toc 表示目录，dlg 表示对话。</p>
          <div class="actions field-action">
            <SettingSelect editable label="字体槽" v-model="slot" :options="slots" />
            <button class="secondary-btn" @click="addFont" :disabled="!slot">选择或替换字体</button>
          </div>
          <div class="typeset-list-row" v-for="(font, i) in s.fonts" :key="font.slot">
            <span>{{ font.slot }} · {{ filename(font.path) }}</span
            ><button class="ghost-btn" @click="s.fonts.splice(i, 1)">移除</button>
          </div>
          <p class="muted">
            字体和规则会自动保存，请确认字体允许嵌入。应用不内置宋体。未设置 body 时，预览和 EPUB 使用设备或阅读器的衬线字体，实际显示以阅读器设置为准。
          </p>
          <TypesetSection :level="2" label="文字规则" :value="s.rules.length + ' 条'">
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
              class="typeset-card"
              v-for="(rule, i) in s.rules"
              :key="i"
            >
              <div class="typeset-card-head">
                <SettingToggle :model-value="!rule.disabled" @update:model-value="rule.disabled = !$event">启用文字规则 {{ i+1 }}</SettingToggle>
                <button class="ghost-btn" @click="s.rules.splice(i, 1)">移除</button>
              </div>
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
              </div>
            </div>
          </TypesetSection>
          <h3 class="group-title">脚注样式</h3>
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
          <div class="layout-toggles">
            <SettingToggle v-model="s.noteBold">脚注加粗</SettingToggle>
            <SettingToggle v-model="s.noteItalic">脚注斜体</SettingToggle>
          </div>
          <label>脚注 CSS 属性<input
              v-model="s.noteCss"
              placeholder="例如 font-size: .85em"
          /></label>
        </TypesetSection>
      </div>
      <div class="typeset-menu-group">
        <p class="typeset-menu-label">图片与目录</p>
        <TypesetSection label="图片布局与尺寸" icon="image" :value="'章头图 · ' + s.edge">
          <h3 class="group-title">插入顺序</h3>
          <SettingToggle v-model="s.inlineBefore">正文插图放在段前</SettingToggle>
          <SettingToggle v-model="s.fullPageAfter">全屏插图放在章节或定位段落之后</SettingToggle>
          <p class="muted">章头图和独立图片页不受页面边距影响。章头图宽度设为 100%，上、左、右间距设为 0，即可贴边显示。</p>
          <h3 class="group-title">章头边缘</h3>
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
          <p v-if="!['方正', '胶片'].includes(s.edge)" class="muted">
            预览展示第一张章头图的效果。后续图片的边缘会随排列顺序变化。
            <template v-if="s.edge === '云边'">云边自带底部渐隐，填 0 使用默认高度 18%。</template>
          </p>
          <h3 class="group-title">裁切与尺寸</h3>
          <SettingToggle v-model="s.trim">添加边缘效果前裁去原图透明边缘和底部留白</SettingToggle>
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
        </TypesetSection>
        <TypesetSection label="独立目录页" icon="queue" :value="s.tocPageSize ? '每页 ' + s.tocPageSize + ' 章' : '关闭'">
          <label>每页章节数（0 关闭）<input type="number" min="0" v-model.number="s.tocPageSize"/></label>
          <p class="muted">填 0 时不在正文前插入目录页，也不打包目录背景图。阅读器的章节导航始终保留。</p>
          <h3 class="group-title" v-if="s.tocPageSize">背景与尺寸</h3>
          <div class="grid" v-if="s.tocPageSize">
            <label>背景轮换页数<input type="number" min="1" v-model.number="s.tocBackgroundInterval"/></label>
            <label>背景最大宽度 px<input type="number" min="0" v-model.number="s.tocBackgroundWidth"/></label>
            <label>目录背景尺寸 %<input type="number" min="1" v-model.number="s.tocSize"/></label>
            <label>底色不透明度 %<input type="number" min="0" max="100" v-model.number="s.opacity"/></label>
          </div>
        </TypesetSection>
      </div>
      <div class="typeset-menu-group">
        <p class="typeset-menu-label">压缩与体积</p>
        <TypesetSection label="图片与字体压缩" icon="image-compress" :value="s.targetKb ? s.targetKb + ' KiB' : '体积不限'">
          <h3 class="group-title">图片压缩</h3>
          <SettingSlider label="JPEG 质量" v-model="s.quality"
            :display-value="`${s.quality}%`" :fill-percent="((s.quality - 1) / 99) * 100" />
          <label
            >图片最长边 px<input type="number" min="0" v-model.number="s.longest"
          /></label>
          <SettingSelect label="PNG 色数" v-model="s.colors" :options="colors" />
          <h3 class="group-title">字体压缩</h3>
          <SettingToggle v-model="s.woff2">将子集字体转为 WOFF2</SettingToggle>
          <p class="muted" v-if="s.woff2">仅在 EPUB 内占用更小时使用 WOFF2。若阅读器无法显示所选字体，请关闭此项并重新导出。</p>
          <h3 class="group-title">输出大小</h3>
          <label
            >目标体积 KiB<input type="number" min="0" v-model.number="s.targetKb"
          /></label>
          <p class="muted">
            尺寸与体积填 0
            表示不限。超出目标时会逐级降低图片质量和分辨率，保留所有章节和素材。
          </p>
        </TypesetSection>
      </div>
    </fieldset>
  </section>
</template>

<style scoped>
.typeset-settings .layout-fields {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}

.typeset-settings .field-action {
  align-items: end;
}

.typeset-settings .field-action > :first-child {
  flex: 3 1 180px;
}

.layout-toggles {
  display: grid;
  gap: var(--layout-gap-2) var(--layout-pad-2xl);
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 190px), 1fr));
}

@container (min-width: 500px) {
  .typeset-settings .layout-fields {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
}

.edges {
  display: grid;
  gap: var(--layout-gap-2);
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
  object-fit: contain;
}

.edges button[aria-pressed="true"] {
  background: var(--accent-soft);
  border-color: var(--accent-border);
  color: var(--accent-dark);
}
</style>
