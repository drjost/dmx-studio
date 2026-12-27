// What this device shows of the scenes: the scene whose contents are open in
// the Scenes panel, which the controls of the Live page mark (FR-1135), and
// the chips ticked for the next Save (FR-1130).
import type { ScenePart } from "../protocol/ScenePart";

export const scenesView = $state<{ selected: string | null; include: ScenePart[] }>({
  selected: null,
  include: [],
});
