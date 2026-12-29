// The numbered changes of the state (ADR-0170): set and remove at a path of
// field names and list positions.

/** `[path, value]` sets, `[path]` removes. */
export type Change = [(string | number)[], unknown] | [(string | number)[]];

type Node = Record<string | number, unknown>;

/**
 * The state after `changes`, or undefined if a path does not fit it. The
 * given state is not changed; parts without a change stay the same objects.
 */
// @req FR-1500, FR-1502
export function applyChanges<T>(state: T, changes: Change[]): T | undefined {
  const copies = new Set<unknown>();
  const copy = (value: unknown): Node | undefined => {
    if (typeof value !== "object" || value === null) return undefined;
    if (copies.has(value)) return value as Node;
    const made = (Array.isArray(value) ? value.slice() : { ...value }) as unknown as Node;
    copies.add(made);
    return made;
  };
  const root = copy(state);
  if (!root) return undefined;
  for (const change of changes) {
    const path = change[0];
    let at = root;
    for (const part of path.slice(0, -1)) {
      const next = copy(at[part]);
      if (!next) return undefined;
      at[part] = next;
      at = next;
    }
    const last = path[path.length - 1];
    if (last === undefined) return undefined;
    if (change.length === 2) at[last] = change[1];
    else Reflect.deleteProperty(at, last);
  }
  return root as T;
}
