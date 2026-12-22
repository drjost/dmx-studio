// Groups of fixtures: select, rename and delete them (US-024).
import type { Group } from "../protocol/Group";
import type { Animation } from "./animations";
import type { Layout } from "./layouts";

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

/** The layouts and animations with every use of the group `from` renamed to `to`. */
export function renameGroupUses(
  from: string,
  to: string,
  layouts: Layout[],
  animations: Animation[],
): { layouts: Layout[]; animations: Animation[] } {
  void [from, to];
  return { layouts, animations };
}
