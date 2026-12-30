// Groups of fixtures: select them and ask before deleting one in use (US-024).
// Renaming and deleting happen in the engine (ADR-0050).
import type { Group } from "../protocol/Group";
import type { Layout } from "../protocol/Layout";
import type { EffectInstance } from "../protocol/EffectInstance";
import { usedLinks } from "./actions";
import { shownName } from "./controlname";

/** The fixtures that selecting the group `name` selects, in their order. */
// @req FR-052
export function selectGroup(groups: Group[], name: string): number[] {
  return [...(groups.find((g) => g.name === name)?.fixtures ?? [])];
}

/** The names of the controls and effect instances that use the group `group`. */
// @req FR-056, FR-396, FR-532, FR-998
export function groupUsers(
  group: string,
  layouts: Layout[],
  instances: EffectInstance[],
): string[] {
  const controls = layouts
    .flatMap((l) => l.pages)
    .flatMap((p) => p.controls)
    .filter(
      (c) =>
        // As the engine counts them (delete_group).
        c.display?.group === group ||
        c.display?.meters?.some((m) => m.type === "GroupChannel" && m.group === group) ||
        [...usedLinks(c), ...(c.rows ?? []).map((r) => r.target)].some(
          (link) =>
            ((link.type === "Attribute" ||
              link.type === "Palette" ||
              link.type === "GroupChannel") &&
              link.group === group) ||
            (link.type === "Group" && link.name === group),
        ),
    )
    .map(shownName);
  const effects = instances
    .filter(
      (i) =>
        i.targets?.some((t) => t.type !== "Fixture" && t.group === group) ||
        Object.values(i.inputs ?? {}).some((c) => c?.from === "GroupChannel" && c.group === group),
    )
    .map((i) => i.name);
  return [...controls, ...effects];
}

/**
 * The question to confirm before deleting the group `group`, naming its
 * users, or `null` if nothing uses it and it can be deleted at once.
 */
// @req FR-056
export function deleteGroupQuestion(
  group: string,
  layouts: Layout[],
  instances: EffectInstance[],
): string | null {
  const users = groupUsers(group, layouts, instances);
  if (users.length === 0) return null;
  return `Group “${group}” is used by ${users.join(", ")}. Delete it anyway?`;
}
