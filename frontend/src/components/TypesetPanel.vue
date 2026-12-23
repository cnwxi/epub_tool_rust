<script setup lang="ts">
import { computed, ref } from "vue";
import type { useTypeset } from "../composables/useTypeset";
import SettingSlider from "./SettingSlider.vue";
import SettingToggle from "./SettingToggle.vue";
import SettingSelect from "./SettingSelect.vue";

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
    presetStatus.value = "已保存精排预设。";
  } else if (action === "apply" && presets.apply(name)) {
    presetStatus.value = "已应用精排预设。";
  } else if (action === "update" && presets.save(name, true)) {
    presetStatus.value = "已更新精排预设。";
  } else if (action === "remove" && presets.remove(name)) {
    selectedPreset.value = "";
    presetStatus.value = "已删除精排预设。";
  }
}
const filename = (path: string) => path.split(/[\\/]/).pop();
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
    await props.studio.addAsset("font", props.mobile);
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <section class="panel content-animated-block" aria-labelledby="typeset-settings">
    <div class="panel-head">
      <h2 id="typeset-settings">批量设置</h2>
      <span class="muted">应用于队列中的所有书籍</span>
    </div>
    <fieldset class="typeset-fields typeset-settings" :disabled="busy || running" aria-labelledby="typeset-settings">
      <p v-if="error" class="problem" role="alert">{{ error }}</p>
      <p v-if="profile.error" class="problem" role="alert">{{ profile.error }}</p>
      <details>
        <summary>精排预设<span class="typeset-value">{{ savedPresets.length }} 个</span></summary>
        <div class="settings-stack">
          <p class="muted">在本机保存批量版式、字体、插图样式和压缩设置。每本书的正文与配图保持独立。</p>
          <div class="actions preset-create-row">
            <label>新预设名称<input v-model="presetName" maxlength="80" @keyup.enter="managePreset('save')" /></label>
            <button type="button" class="secondary-btn" :disabled="!presetName.trim()" @click="managePreset('save')">保存为新预设</button>
          </div>
          <template v-if="savedPresets.length">
            <SettingSelect label="已保存的预设" v-model="selectedPreset" :options="savedPresetOptions" />
            <div class="actions">
              <button type="button" class="secondary-btn" :disabled="!hasSelectedPreset" @click="managePreset('apply')">应用预设</button>
              <button type="button" class="secondary-btn" :disabled="!hasSelectedPreset" @click="managePreset('update')">用当前设置更新</button>
              <button type="button" class="ghost-btn" :disabled="!hasSelectedPreset" @click="managePreset('remove')">删除预设</button>
            </div>
          </template>
          <p v-if="presetError" class="problem" role="alert">{{ presetError }}</p>
          <p v-if="presetStatus" class="muted" role="status">{{ presetStatus }}</p>
        </div>
      </details>
      <details>
        <summary>阅读版式与 CSS<span class="typeset-value">{{ s.line }} 倍行高</span></summary>
        <div class="settings-stack">
          <div class="grid layout-fields">
            <label v-for="(label, key) in layout" :key="key"
              >{{ label
              }}<input type="number" min="0" step="0.1" v-model.number="s[key]"
            /></label>
            <label>章标题字号 em<input type="number" min="0.1" step="0.01" v-model.number="s.titleSize" /></label>
          </div>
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
        <summary>字体、文字规则与脚注<span class="typeset-value">{{ s.fonts.length ? `${s.fonts.length} 款字体` : "默认字体" }}</span></summary>
        <div class="settings-stack">
          <p class="muted">
            自动保存字体与规则。请确认字体允许嵌入。body 正文、title 章名、toc
            目录、dlg 对话，也可自定义槽名。
          </p>
          <p class="muted">
            未为 body 选择字体时，正文预览和 EPUB 使用设备或阅读器的衬线字体回退，外观因平台而异。应用不内置宋体；阅读器也可能使用自己的字体设置。
          </p>
          <SettingSelect
            editable
            label="字体槽"
            v-model="slot"
            :options="slots"
          />

          <button class="secondary-btn" @click="addFont" :disabled="!slot">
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
        <summary>图片布局与尺寸<span class="typeset-value">章头图 · {{ s.edge }}</span></summary>
        <div class="settings-stack">
          <p class="muted">在「单本编辑」中为每本书添加图片。以下参数统一控制排版和处理方式。</p>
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
          <p v-if="!['方正', '胶片'].includes(s.edge)" class="muted">
            预览展示第一张章头图的效果。后续图片的边缘会随排列顺序变化。
            <template v-if="s.edge === '云边'">云边自带底部渐隐，填 0 使用默认高度 18%。</template>
          </p>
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
        </div>
      </details>
      <details>
        <summary>独立目录页<span class="typeset-value">{{ s.tocPageSize ? `每页 ${s.tocPageSize} 章` : "关闭" }}</span></summary>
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
        <summary>图片与字体压缩<span class="typeset-value">{{ s.targetKb ? `${s.targetKb} KiB` : "体积不限" }}</span></summary>
        <div class="settings-stack">
          <SettingSlider label="JPEG 质量" v-model="s.quality"
            :display-value="`${s.quality}%`" :fill-percent="((s.quality - 1) / 99) * 100" />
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
  </section>
</template>

<style scoped>
.panel-head .muted {
  margin: 0;
}

.typeset-settings {
  container-type: inline-size;
}

.typeset-settings .layout-fields {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}

@container (min-width: 500px) {
  .typeset-settings .layout-fields {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
}

.typeset-value {
  margin-left: auto;
  font-size: 13px;
  font-weight: 400;
  color: var(--text-secondary);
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
