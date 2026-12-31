export type InitialPosition = "dropped" | "raised";

export function initialLayout(size: number, position: InitialPosition, indent: number) {
  const enabled = size > 0;
  return {
    dropSize: enabled ? size : 0,
    initialRaised: enabled && position === "raised",
    initialIndent: enabled && indent > 0 ? indent : 0,
  };
}
