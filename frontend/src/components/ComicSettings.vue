<script setup lang="ts">
import { computed } from "vue";
import { validComic, type ComicBook } from "../composables/comic";
import SettingToggle from "./SettingToggle.vue";
import SettingSelect from "./SettingSelect.vue";
import SettingSlider from "./SettingSlider.vue";
import TypesetSection from "./TypesetSection.vue";

const props = defineProps<{ book: ComicBook }>();
const initiallyInvalid = !validComic(props.book);
const widths = [0, 800, 1080, 1440, 1600, 2048].map(value => ({ value, label: value ? value + " px" : "原始宽度" }));
const compressed = computed({
  get: () => props.book.jpegQuality > 0,
  set: enabled => { props.book.jpegQuality = enabled ? 85 : 0; },
});
</script>

<template>
  <div class="typeset-menu-group">
    <p class="typeset-menu-label">书籍信息</p>
    <TypesetSection label="基本信息与简介" icon="metadata" :open="initiallyInvalid"
      :value="validComic(book) ? book.language : '请检查书名和语言'">
      <div class="grid">
        <label>书名<input v-model="book.title" required /></label>
        <label>作者<input v-model="book.author" placeholder="选填" /></label>
        <label>语言<input v-model.trim="book.language" placeholder="zh-CN、ja、en" /></label>
      </div>
      <p v-if="!validComic(book)" class="muted" role="alert">请填写书名和有效的语言代码。</p>
      <label>出版社<input v-model="book.publisher" /></label>
      <label>简介<textarea v-model="book.description" rows="3" /></label>
    </TypesetSection>
  </div>
  <div class="typeset-menu-group">
    <p class="typeset-menu-label">阅读与排版</p>
    <TypesetSection label="阅读方向与双页展开" icon="comic"
      :value="(book.rtl ? '从右向左' : '从左向右') + (book.spread ? ' · 双页' : ' · 单页')">
      <SettingToggle v-model="book.rtl" description="关闭时从左向右翻页">从右向左阅读</SettingToggle>
      <SettingToggle v-model="book.spread" description="允许阅读器并排显示两页，封面与未拆分的横图单独显示">双页展开</SettingToggle>
    </TypesetSection>
    <TypesetSection label="横图拆分" icon="image" :value="book.splitWide ? '开启' : '关闭'">
      <SettingToggle v-model="book.splitWide" description="包括封面在内，所有横图均从中间分割，按阅读方向排列">拆分横图</SettingToggle>
    </TypesetSection>
  </div>
  <div class="typeset-menu-group">
    <p class="typeset-menu-label">图片处理</p>
    <TypesetSection label="图片尺寸与压缩" icon="image-compress"
      :value="(book.maxWidth ? book.maxWidth + ' px' : '原始宽度') + (compressed ? ' · JPEG ' + book.jpegQuality : '')">
      <SettingSelect v-model="book.maxWidth" label="单页最大宽度" :options="widths" />
      <SettingToggle v-model="compressed" description="关闭时保留原图，裁切、旋转或缩小后使用 PNG">转为 JPEG</SettingToggle>
      <SettingSlider v-if="compressed" v-model="book.jpegQuality" label="JPEG 质量" :display-value="String(book.jpegQuality)" :fill-percent="book.jpegQuality" />
    </TypesetSection>
  </div>
</template>
