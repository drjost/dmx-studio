// Scenes as snapshots of the Live controls and the look (ADR-0127): their
// parts, what the desk shows of them and the messages to save and recall.
import { percentText } from "./format";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { Scene } from "../protocol/Scene";
import type { ScenePart } from "../protocol/ScenePart";
import type { State } from "../protocol/State";
import { shownName } from "./controlname";
import { outputName, outputsOf } from "./rows";

/** The scene every show has; it cannot be renamed, deleted or unticked. */
// @req FR-1126
export const DEFAULT_SCENE = "Default";

/** The first choice of the scene picker and the Scenes panel (FR-1419). */
export const NO_SCENE = "No scene";

/** Leaves the current scene (FR-1509). */
// @req FR-1509, FR-1419
export const leaveSceneMessage = (): ClientMessage => ({ type: "LeaveScene" });

/** The name of the Scenes toggle; on a wide screen it says which scene is current. */
// @req FR-1132, FR-1420
export function scenesToggle(show: State, wide: boolean): string {
  return wide ? `Scenes · ${show.current_scene ?? NO_SCENE}` : "Scenes";
}

// @req FR-015
export function renameSceneMessage(from: string, to: string): ClientMessage {
  return { type: "RenameScene", from, to: to.trim() };
}

// @req FR-015
export function deleteSceneMessage(name: string): ClientMessage {
  return { type: "DeleteScene", name };
}

// @req FR-013
export function recallSceneMessage(name: string): ClientMessage {
  return { type: "RecallScene", name };
}

/** Brings the current scene back at once; another scene is recalled with its fade. */
// @req FR-1637
export function resetSceneMessage(name: string): ClientMessage {
  return { type: "ResetScene", name };
}

/** The fixtures whose look the scene holds. */
export function lookFixtures(scene: Scene): number[] {
  return [
    ...new Set([
      ...(scene.looks ?? []),
      ...scene.values.map((v) => v.fixture),
      ...(scene.colours ?? []).map((c) => c.fixture),
    ]),
  ];
}

/** How many parts the scene holds. */
export function partCount(scene: Scene): number {
  return (
    new Set([
      ...Object.keys(scene.controls ?? {}),
      ...(scene.unset_controls ?? []),
      ...Object.keys(scene.outputs ?? {}),
    ]).size +
    Object.keys(scene.effects ?? {}).length +
    (scene.palette ? 1 : 0) +
    lookFixtures(scene).length +
    (scene.group_faders ?? []).length
  );
}

/** "3 parts · 2 s", as a scene button and the scene list say it. */
// @req FR-1137
export function sceneSummary(scene: Scene): string {
  const parts = partCount(scene);
  return `${parts} part${parts === 1 ? "" : "s"} · ${scene.fade_ms / 1000} s`;
}

/** Whether the scene `name` is the current one and whether it is modified. */
// @req FR-1125, FR-1137
export function sceneMark(show: State, name: string): "off" | "active" | "modified" {
  if (show.current_scene !== name) return "off";
  return show.scene_modified ? "modified" : "active";
}

/** The status of the current scene in the SCENE block; `fadingMs` is the time a recall still fades. */
// @req FR-1128
export function statusText(show: State, fadingMs: number): string {
  if (show.current_scene === undefined) return NO_SCENE;
  if (fadingMs > 0) return `fading ${Math.ceil(fadingMs / 1000)} s`;
  return show.scene_modified ? "● modified" : "as saved";
}

export function samePart(a: ScenePart, b: ScenePart): boolean {
  return partKey(a) === partKey(b);
}

export function partKey(part: ScenePart): string {
  switch (part.type) {
    case "Control":
      return `control:${part.name}`;
    case "Effect":
      return `effect:${part.name}`;
    case "Palette":
      return "palette";
    case "Look":
      return `look:${part.fixture}`;
    // @req FR-1594
    case "GroupFader":
      return `group-fader:${part.group}:${part.channel}`;
  }
}

/** Whether the scene holds the fader or knob as "not set". */
// @req FR-1633
const isUnset = (scene: Scene, control: string): boolean =>
  (scene.unset_controls ?? []).includes(control);

/** Whether the scene holds the part. */
export function holds(scene: Scene, part: ScenePart): boolean {
  switch (part.type) {
    case "Control":
      return (
        scene.controls?.[part.name] !== undefined ||
        scene.outputs?.[part.name] !== undefined ||
        isUnset(scene, part.name)
      );
    case "Effect":
      return scene.effects?.[part.name] !== undefined;
    case "Palette":
      return scene.palette !== undefined;
    case "Look":
      return lookFixtures(scene).includes(part.fixture);
    case "GroupFader":
      return (scene.group_faders ?? []).some(
        (f) => f.group === part.group && f.channel === part.channel,
      );
  }
}

/**
 * Whether the control is a part of scenes: a fader or knob, and an XY pad,
 * colour mixer or colour picker with outputs and link rows.
 */
// @req FR-1520
export const isScenePart = (control: Control): boolean =>
  control.kind === "Fader" ||
  control.kind === "Knob" ||
  ((control.rows?.length ?? 0) > 0 && outputsOf(control).length > 0);

/** The controls of the control pages that are parts of scenes, each name once. */
export function partControls(show: State): Control[] {
  const found = new Map<string, Control>();
  for (const control of (show.layouts ?? []).flatMap((l) => l.pages.flatMap((p) => p.controls))) {
    if (isScenePart(control) && !found.has(control.name)) {
      found.set(control.name, control);
    }
  }
  return [...found.values()];
}

/** The name a part shows. */
// @req FR-396, FR-1130, FR-1134
export function partName(show: State, part: ScenePart): string {
  switch (part.type) {
    case "Control": {
      const control = partControls(show).find((c) => c.name === part.name);
      return control ? shownName(control) : part.name;
    }
    case "Effect":
      return part.name;
    case "Palette":
      return "Master palette";
    case "Look":
      return show.fixtures.find((f) => f.id === part.fixture)?.name ?? `Fixture ${part.fixture}`;
    case "GroupFader":
      return `${part.group} › ${part.channel}`;
  }
}

const OUTPUTS = ["X", "Y", "Red", "Green", "Blue", "White", "Amber", "Uv"] as const;

/** What the scene stores for the part, as the contents list it; empty if it does not hold it. */
// @req FR-1134
export function storedText(scene: Scene, part: ScenePart): string {
  if (!holds(scene, part)) return "";
  switch (part.type) {
    case "Control": {
      // @req FR-1633
      if (isUnset(scene, part.name)) return "not set";
      // @req FR-1520: the outputs of a pad or mixer, such as "X 40% · Y 75%".
      const outputs = scene.outputs?.[part.name];
      if (!outputs) return `${percentText(scene.controls?.[part.name] ?? 0)}`;
      return OUTPUTS.flatMap((output) => {
        const level = outputs[output];
        return level === undefined ? [] : [`${outputName(output)} ${Math.round(level)}%`];
      }).join(" · ");
    }
    case "Effect": {
      const effect = scene.effects?.[part.name];
      if (!effect) return "";
      return effect.running
        ? `running · speed ${percentText(effect.speed)} · size ${percentText(effect.size)}`
        : "stopped";
    }
    case "Palette":
      return scene.palette ?? "";
    case "Look": {
      const values = scene.values.filter((v) => v.fixture === part.fixture).length;
      const colour = scene.colours?.find((c) => c.fixture === part.fixture)?.colour;
      const text = `${values} value${values === 1 ? "" : "s"}`;
      return colour ? `${colour} · ${text}` : text;
    }
    case "GroupFader":
      return percentText(
        scene.group_faders?.find((f) => f.group === part.group && f.channel === part.channel)
          ?.level ?? 0,
      );
  }
}

/** Every part of the show: controls, effects, the palette and the looks. */
export function showParts(show: State): ScenePart[] {
  return [
    ...partControls(show).map((c): ScenePart => ({ type: "Control", name: c.name })),
    ...(show.effects?.instances ?? []).map((i): ScenePart => ({ type: "Effect", name: i.name })),
    ...(show.master_palette !== undefined ? [{ type: "Palette" } as ScenePart] : []),
    ...show.fixtures.map((f): ScenePart => ({ type: "Look", fixture: f.id })),
    // @req FR-1594: include stored faders even while released.
    ...[
      ...new Map(
        [...show.scenes.flatMap((s) => s.group_faders ?? []), ...(show.group_hand ?? [])].map(
          (f) => [`${f.group}\u0000${f.channel}`, f] as const,
        ),
      ).values(),
    ].map((f): ScenePart => ({ type: "GroupFader", group: f.group, channel: f.channel })),
  ];
}

/** Why the part cannot be added to the scene; empty if it can, or if the scene holds it. */
// @req FR-1594, FR-1134
export function cannotAdd(show: State, scene: Scene, part: ScenePart): string {
  if (part.type !== "GroupFader" || holds(scene, part)) return "";
  const sending = (show.group_hand ?? []).some(
    (f) => f.group === part.group && f.channel === part.channel,
  );
  return sending ? "" : "not sending";
}

export function partKind(part: ScenePart): string {
  if (part.type === "GroupFader") return "group fader";
  return part.type === "Control" ? "control" : part.type.toLowerCase();
}

/** The changed parts the current scene does not hold, which Save offers. */
// @req FR-1130
export function changedOutside(show: State): ScenePart[] {
  const scene = show.scenes.find((s) => s.name === show.current_scene);
  if (!scene) return [];
  return (show.changed_parts ?? []).filter((p) => !holds(scene, p));
}

/** What a control of the Live page shows while the panel shows `scene` (FR-1135). */
// @req FR-1135
export function controlTag(
  show: State,
  scene: string,
  name: string,
): { framed: boolean; text: string } | null {
  const shown = show.scenes.find((s) => s.name === scene);
  if (!shown) return null;
  const part: ScenePart = { type: "Control", name };
  const current = show.scenes.find((s) => s.name === show.current_scene);
  const changed = current && (show.changed_parts ?? []).some((p) => samePart(p, part));
  const framed = holds(shown, part);
  if (changed) {
    const held = holds(current, part);
    return { framed, text: `changed ${held ? "since" : "· not in"} ${current.name}` };
  }
  return {
    framed,
    text: framed ? `in ${scene}: ${storedText(shown, part)}` : `not in ${scene}`,
  };
}

export const saveMessage = (include: ScenePart[]): ClientMessage => ({
  type: "SaveCurrentScene",
  include,
});
export const saveAsNewMessage = (): ClientMessage => ({ type: "SaveSceneAsNew" });
export const partMessage = (scene: string, part: ScenePart, on: boolean): ClientMessage => ({
  type: "SetScenePart",
  scene,
  part,
  on,
});
export const fadeMessage = (scene: string, seconds: number): ClientMessage => ({
  type: "SetSceneFade",
  scene,
  fade_ms: Math.max(0, Math.min(600, seconds || 0)) * 1000,
});
export const keepOnlyMessage = (scene: string, fixtures: number[]): ClientMessage => ({
  type: "KeepOnlyFixtures",
  scene,
  fixtures,
});

/** The chosen scenes of a scene list with `name` added at the end, or taken out. */
// @req FR-1138
export function toggleListed(chosen: string[], name: string): string[] {
  return chosen.includes(name) ? chosen.filter((n) => n !== name) : [...chosen, name];
}

/** The chosen scenes with the one at `at` moved by `by` places. */
// @req FR-1138
export function moveListed(chosen: string[], at: number, by: number): string[] {
  const next = [...chosen];
  const to = at + by;
  const [name] = next.splice(at, 1);
  if (name === undefined || to < 0 || to > next.length) return chosen;
  next.splice(to, 0, name);
  return next;
}

/** Allows buttons to save scenes, or not (Q-563). */
// @req FR-1065
export const buttonsSaveMessage = (on: boolean): ClientMessage => ({ type: "SetButtonsSave", on });
