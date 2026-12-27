// Which steps of a definition are folded to a narrow column, kept on the
// device per definition and step id.
// @req FR-1002

const key = (definition: string) => `dmx.effects.folded.${definition}`;

export function foldedSteps(storage: Storage, definition: string): number[] {
  try {
    const stored: unknown = JSON.parse(storage.getItem(key(definition)) ?? "[]");
    return Array.isArray(stored) ? stored.filter((id) => typeof id === "number") : [];
  } catch {
    return [];
  }
}

export function storeFolded(storage: Storage, definition: string, ids: number[]): void {
  try {
    if (ids.length) storage.setItem(key(definition), JSON.stringify(ids));
    else storage.removeItem(key(definition));
  } catch {
    // Without storage the choice lasts until the editor is left.
  }
}

/** Takes the choice along with a renamed definition; null drops a deleted one. */
export function moveFolded(storage: Storage, from: string, to: string | null): void {
  const ids = foldedSteps(storage, from);
  storeFolded(storage, from, []);
  if (to !== null) storeFolded(storage, to, ids);
}
