// Groups of fixtures: select them and ask before deleting one in use (US-024).
// Renaming and deleting happen in the engine (ADR-0050).
import type { Group } from "../protocol/Group";
import type { Layout } from "../protocol/Layout";
import type { Animation } from "./animations";

/** The fixtures that selecting the group `name` selects, in their order. */
// @req FR-052
export function selectGroup(groups: Group[], name: string): number[] {
  return [...(groups.find((g) => g.name === name)?.fixtures ?? [])];
}

/** The names of the controls and animations that use the group `group`. */
// @req FR-056
export function groupUsers(group: string, layouts: Layout[], animations: Animation[]): string[] {
  const controls = layouts
    .flatMap((l) => l.pages)
    .flatMap((p) => p.controls)
    .filter((c) =>
      [...(c.link ? [c.link] : []), ...(c.targets ?? [])].some(
        (link) =>
          ((link.type === "Attribute" || link.type === "Palette") && link.group === group) ||
          (link.type === "Group" && link.name === group),
      ),
    )
    .map((c) => c.name);
  const running = animations.filter((a) => a.group === group).map((a) => a.name);
  return [...controls, ...running];
}

/**
 * The question to confirm before deleting the group `group`, naming its
 * users, or `null` if nothing uses it and it can be deleted at once.
 */
// @req FR-056
export function deleteGroupQuestion(
  group: string,
  layouts: Layout[],
  animations: Animation[],
): string | null {
  const users = groupUsers(group, layouts, animations);
  if (users.length === 0) return null;
  return `Group "${group}" is used by ${users.join(", ")}. Delete it anyway?`;
}
