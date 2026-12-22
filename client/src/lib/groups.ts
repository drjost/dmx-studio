// Groups of fixtures: select them and ask before deleting one in use (US-024).
// Renaming and deleting happen in the engine (ADR-0050).
import type { Group } from "../protocol/Group";
import type { Layout } from "../protocol/Layout";
import type { Animation } from "./animations";

/** The fixtures that selecting the group `name` selects, in their order. */
export function selectGroup(groups: Group[], name: string): number[] {
  void [groups, name];
  return [];
}

/** The names of the controls and animations that use the group `group`. */
export function groupUsers(group: string, layouts: Layout[], animations: Animation[]): string[] {
  void [group, layouts, animations];
  return [];
}

/**
 * The question to confirm before deleting the group `group`, naming its
 * users, or `null` if nothing uses it and it can be deleted at once.
 */
export function deleteGroupQuestion(
  group: string,
  layouts: Layout[],
  animations: Animation[],
): string | null {
  void [group, layouts, animations];
  return null;
}
