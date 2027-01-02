// These selectors describe the markup emitted by ChapterLayout and Typography.
const targets = {
  "章头图": "img.header",
  "章标题": ".chapter > h1",
  "正文": ".chapter > p",
  "插图": ".inline, .full",
  "脚注": ".chapter > aside.note",
};

type Position = { progress: number; group?: string; index?: number; offset?: number; text?: string };

export function createReader(frame: HTMLIFrameElement, exit: () => void) {
  const doc = frame.contentDocument!;
  const root = doc.documentElement;
  const blocks = new Map<Element, { group: string; index: number }>();
  const groups = new Map<string, Element[]>();
  for (const [group, selector] of Object.entries(targets)) {
    const items = Array.from(doc.querySelectorAll(selector));
    if (!items.length) continue;
    groups.set(group, items);
    items.forEach((item, index) => blocks.set(item, { group, index }));
  }
  const ordered = Array.from(doc.querySelectorAll(Object.values(targets).join(", ")));
  function measure(): Position {
    if (!root.scrollTop) return { progress: 0 };
    const progress = root.scrollTop / Math.max(1, root.scrollHeight - root.clientHeight);
    // Find the first visible block without measuring every paragraph on every scroll.
    let start = 0;
    let end = ordered.length;
    while (start < end) {
      const mid = (start + end) >>> 1;
      if (ordered[mid].getBoundingClientRect().bottom <= 0) start = mid + 1;
      else end = mid;
    }
    const item = ordered[start];
    if (!item) return { progress };
    const rect = item.getBoundingClientRect();
    return { progress, ...blocks.get(item), offset: -rect.top / Math.max(1, rect.height) };
  }
  function restore(position: Position) {
    const item = position.group && groups.get(position.group)?.[position.index ?? 0];
    if (item) {
      const rect = item.getBoundingClientRect();
      root.scrollTop += rect.top + rect.height * (position.offset ?? 0);
    } else {
      root.scrollTop = position.progress * (root.scrollHeight - root.clientHeight);
    }
  }
  let position: Position = { progress: 0 };
  let lastJump: { group: string; index: number; top: number } | undefined;
  let width = frame.clientWidth;
  let height = frame.clientHeight;
  function remember() {
    if (lastJump && root.scrollTop !== lastJump.top) lastJump = undefined;
    if (width === frame.clientWidth && height === frame.clientHeight) position = measure();
  }
  const observer = new ResizeObserver(() => {
    if (!frame.clientWidth || !frame.clientHeight) return;
    width = frame.clientWidth;
    height = frame.clientHeight;
    restore(position);
  });
  observer.observe(frame);
  doc.addEventListener("scroll", remember);
  doc.addEventListener("keydown", event => {
    if (event.key === "Escape") exit();
  });
  return {
    targets: [...groups.keys()],
    position(): Position {
      if (position.group !== "正文" || position.index === undefined) return position;
      const text = groups.get("正文")?.[position.index]?.textContent;
      return { ...position, text: text || undefined };
    },
    resume(previous: Position) {
      position = previous;
      // Match only when replacing the document, never during scroll or resize.
      const paragraphs = groups.get("正文");
      if (previous.group === "正文" && previous.text && previous.index !== undefined && paragraphs) {
        const index = previous.index;
        if (paragraphs[index]?.textContent !== previous.text) {
          let nearest: number | undefined;
          paragraphs.forEach((item, i) => {
            if (item.textContent === previous.text &&
                (nearest === undefined || Math.abs(i - index) < Math.abs(nearest - index))) nearest = i;
          });
          if (nearest !== undefined) position = { ...previous, index: nearest };
        }
      }
      restore(position);
    },
    jump(group: string) {
      const items = groups.get(group);
      if (!items) return;
      // Several targets near the end can share the same clamped scroll position.
      const index = lastJump?.group === group && lastJump.top === root.scrollTop
        ? (lastJump.index + 1) % items.length
        : Math.max(0, items.findIndex(item => item.getBoundingClientRect().top > 1));
      root.scrollTop += items[index].getBoundingClientRect().top;
      lastJump = { group, index, top: root.scrollTop };
      remember();
    },
    dispose: () => observer.disconnect(),
  };
}
