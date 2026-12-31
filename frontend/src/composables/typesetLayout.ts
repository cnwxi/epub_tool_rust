export function paragraphCss(indent: number, spacing: number, keepDropIndent: boolean) {
  const paragraphs = `p{text-indent:${indent}em;margin:${spacing}em 0}`;
  if (!keepDropIndent || !(indent > 0)) return paragraphs;

  // Reserve space before the floated initial in paragraph ems, even inside a styled span.
  return paragraphs + `p.opening:before{content:"";float:left;width:${indent}em;height:1em}`;
}
