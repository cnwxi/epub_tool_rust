export const sampleChapter = {
  title: "第一章　河岸的早晨",
  text: [
    "天刚亮，河面还是一片银灰。沿岸的石阶湿漉漉的，卖早点的人已经推着车到了桥头。揭开笼屉，白汽一下子漫过了半座小桥。",
    "“今天的头班船，几点开？”",
    "老人没有看表，朝上游指了指。芦苇荡的尽头，先是露出一截竹篙，接着是一叶乌篷船。{{注:乌篷船因竹篾编成的船篷涂成黑色而得名。}}",
    "她把信封夹回书里，沿着石阶走下去。水面上映着一排新刷的白墙，船过的地方，窗子一扇一扇地碎了，又慢慢合上。",
    "船头堆着几筐带露水的菱角。船夫从筐底抽出一块木板，架到岸上，招呼她坐在靠窗的位置。",
    "“还是去老渡口？”他问。",
    "隔了这么多年，竟然还有人认得她。她点了点头，把书放在膝上，翻到夹着信的那一页。",
    "那是一张手绘的地图。河道拐弯的地方，有人用蓝铅笔画了一颗很小的星。旁边写着，沿岸往东走，见到第一棵桂花树就到了。",
    "太阳越过屋脊。开船的时候，小镇的钟刚好敲了六下。",
  ].join("\n"),
};

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

export function previewPreferences(value?: unknown) {
  const saved = (value ?? {}) as Record<string, unknown>;
  return {
    collapsed: saved.collapsed === true,
    narrow: saved.narrow === true,
    width: Number.isFinite(saved.width) ? clamp(Number(saved.width), 25, 65) : 60,
    height: Number.isFinite(saved.height) ? clamp(Number(saved.height), 20, 65) : 40,
  };
}

export const dividerSize = 10;

// Measurements exclude the command bar, app navigation and system insets.
export function previewLayout(width: number, height: number, preferences: ReturnType<typeof previewPreferences>, typing = false) {
  const stacked = width < 650;
  const extent = Math.max(1, (stacked ? height : width) - dividerSize);
  const compact = stacked && height < 350;
  const minPreview = stacked ? (compact ? 72 : 120) : 280;
  const minEditor = stacked ? (compact && !typing ? 120 : 180) : Math.min(340, extent * 0.4);
  const min = Math.min(stacked ? 40 : 45, Math.max(stacked ? 20 : 25, minPreview / extent * 100));
  const max = Math.max(min, Math.min(65, 100 - minEditor / extent * 100));
  const ratio = clamp(stacked ? preferences.height : preferences.width, min, max);
  return { stacked, compact, extent, min, max, ratio };
}
