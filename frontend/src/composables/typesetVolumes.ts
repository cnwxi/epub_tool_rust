import type { Book } from "./useTypeset";

type Chapter = Book["chapters"][number];

// Imported books and older drafts already describe a complete directory.
export function initializeVolumes(book: Book) {
  if (book.autoVolume !== undefined) return;
  book.autoVolume = true;
  let inVolume = false;
  for (const chapter of book.chapters) {
    const hasVolume = !!chapter.volume.trim();
    if (inVolume && !hasVolume) chapter.endVolume = true;
    inVolume = hasVolume;
  }
}

export function volumePaths(book: Book) {
  let previous = "";
  return book.chapters.map(({ volume, endVolume }) => {
    if (!book.autoVolume) return volume;
    previous = volume.trim() || (endVolume ? "" : previous);
    return previous;
  });
}

export function wireChapter({ title, text, tocParent, volume }: Chapter, path = volume) {
  return { title, text, tocParent, volume: path };
}

// Keep inherited names out of the editable draft, including after export.
export function wireBook(book?: Book) {
  if (!book) return;
  const { autoVolume, chapters, ...metadata } = book;
  const paths = volumePaths(book);
  return { ...metadata, chapters: chapters.map((c, i) => wireChapter(c, paths[i])) };
}

export function isImagePage(text: string) {
  return !!text.trim() && text.trim().split("\n").every(line =>
    /^\{\{图页:\d+-[0-9a-f]{8}\}\}$/.test(line.trim()));
}

export function canMergePrevious(chapters: Chapter[], index: number) {
  const previous = chapters[index - 1];
  const current = chapters[index];
  return !!previous && !!current && !isImagePage(previous.text) && !isImagePage(current.text);
}

export function restoreVolumeEdits(result: Book, original: Book | undefined, action: string) {
  if (!original) return initializeVolumes(result);
  result.autoVolume = original.autoVolume;
  if (action === "split") return;
  // The core keeps the first chapter of each adjacent (title, volume) group.
  const paths = action === "merge" ? volumePaths(original) : undefined;
  let next = 0;
  original.chapters.forEach((chapter, i) => {
    const previous = original.chapters[i - 1];
    if (paths && previous && paths[i] === paths[i - 1] && chapter.title === previous.title &&
        canMergePrevious(original.chapters, i)) return;
    const edited = result.chapters[next++];
    edited.volume = chapter.volume;
    if (chapter.endVolume) edited.endVolume = true;
  });
}
