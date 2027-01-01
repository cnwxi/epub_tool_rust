const escapeText = (value: string) => value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const escapeAttribute = (value: string) => escapeText(value).replace(/"/g, "&quot;");

function serializeNode(node: Node, depth: number): string[] {
  const indent = "  ".repeat(depth);
  if (node.nodeType === Node.PROCESSING_INSTRUCTION_NODE) {
    const instruction = node as ProcessingInstruction;
    return [`${indent}<?${instruction.target}${instruction.data ? ` ${instruction.data}` : ""}?>`];
  }
  if (node.nodeType === Node.COMMENT_NODE) return [`${indent}<!--${node.nodeValue ?? ""}-->`];
  if (node.nodeType === Node.TEXT_NODE) {
    const value = node.nodeValue ?? "";
    return value.trim() ? [`${indent}${escapeText(value.trim())}`] : [];
  }
  if (node.nodeType !== Node.ELEMENT_NODE) return [];

  const element = node as Element;
  const attributes = [...element.attributes]
    .map(attribute => ` ${attribute.name}="${escapeAttribute(attribute.value)}"`)
    .join("");
  const start = `<${element.tagName}${attributes}`;
  const children = [...element.childNodes];
  if (!children.length) return [`${indent}${start} />`];

  if (children.every(child => child.nodeType === Node.TEXT_NODE)) {
    const value = children.map(child => child.nodeValue ?? "").join("");
    if (!value.trim()) return [`${indent}${start} />`];
    return [`${indent}${start}>${escapeText(value.trim())}</${element.tagName}>`];
  }

  const lines = [`${indent}${start}>`];
  for (const child of children) lines.push(...serializeNode(child, depth + 1));
  lines.push(`${indent}</${element.tagName}>`);
  return lines;
}

export function formatOpfXml(xml: string): string {
  const document = new DOMParser().parseFromString(xml, "application/xml");
  if (document.querySelector("parsererror")) return xml;
  return [...document.childNodes].flatMap(node => serializeNode(node, 0)).join("\n");
}
