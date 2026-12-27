// The press and release lists of a button (FR-1050 to FR-1054, ADR-0125):
// how a button written short, with targets and one behaviour (as drops and
// linked Switch inputs write it), reads as actions, and how the actions read
// as targets for what shows and links them. Free of the DOM.
import type { Action } from "../protocol/Action";
import type { Behaviour } from "../protocol/Behaviour";
import type { Control } from "../protocol/Control";
import type { Link } from "../protocol/Link";
import type { TargetSend } from "../protocol/TargetSend";

/** Whether the control is written as action lists. */
export function hasActions(control: Control): boolean {
  return !!(control.latch || control.press?.length || control.release?.length);
}

/** Whether the action lasts only while the button is held or on (FR-1052). */
// @req FR-1052
export function isFlashAction(action: Action): boolean {
  switch (action.type) {
    case "FlashScene":
    case "FlashEffect":
    case "FlashGroup":
    case "FlashFixture":
    case "FlashFixtures":
    case "FlashChannel":
    case "FlashSwitch":
      return true;
    default:
      return false;
  }
}

function linksOf(control: Control): Link[] {
  if (control.targets && control.targets.length > 0) return control.targets;
  return control.link ? [control.link] : [];
}

/** The behaviour of a button that has targets: the one set, else the one its targets suggest. */
// @req FR-399, FR-950, FR-818
export function legacyBehaviour(control: Control): Behaviour {
  if (control.behaviour) return control.behaviour;
  const targets = linksOf(control);
  if (targets[0]?.type === "Flash") return "Flash";
  if (targets[0]?.type === "MasterPalette") return "Palette";
  if (targets.length > 0 && targets.every((t) => t.type === "Effect")) return "Toggle";
  return "Go";
}

const channelKey = (universe: number, channel: number) => `channel:${universe}.${channel}`;

/** What a Flash button did with a target while held. */
function flashAction(target: Link, level: number): Action | null {
  switch (target.type) {
    case "Scene":
      return { type: "FlashScene", name: target.name };
    case "Flash":
      if (target.target.type === "Scene") return { type: "FlashScene", name: target.target.name };
      if (target.target.type === "Fixtures") {
        return { type: "FlashFixtures", fixtures: target.target.fixtures };
      }
      return { type: "FlashSwitch" };
    case "Channel":
      return { type: "FlashChannel", universe: target.universe, channel: target.channel, level };
    case "Effect":
      return { type: "FlashEffect", name: target.name };
    case "Group":
      return { type: "FlashGroup", group: target.name };
    case "Attribute":
      return target.group === undefined ? null : { type: "FlashGroup", group: target.group };
    case "Fixture":
      return { type: "FlashFixture", fixture: target.fixture };
    default:
      return null;
  }
}

/** What a press of a Go button did with a target. */
function goAction(target: Link): Action | null {
  switch (target.type) {
    case "Scene":
      return { type: "RecallScene", name: target.name };
    case "Effect":
      return { type: "StartEffect", name: target.name };
    case "Function":
      return { type: "Function", function: target.function };
    case "Blackout":
      return { type: "Blackout", mode: "Toggle" };
    case "Freeze":
      return { type: "Freeze", mode: "Toggle" };
    case "MasterPalette":
      return { type: "MasterPalette", palette: target.palette, change: target.change };
    case "Clip":
      return { type: "LaunchClip", column: target.column, scene: target.scene };
    case "Row":
      return { type: "LaunchRow", scene: target.scene };
    case "StopColumn":
      return { type: "StopColumn", column: target.column };
    default:
      return null;
  }
}

/** What a Toggle button did on the press that found everything running. */
export function releaseOfToggle(press: Action[]): Action[] {
  const effects = press.some((a) => a.type === "StartEffect");
  // Without an effect a Toggle button did the same on every press.
  if (!effects) return [...press];
  return press.flatMap((a): Action[] => {
    if (a.type === "StartEffect") return [{ type: "StopEffect", name: a.name }];
    return ["Blackout", "Freeze", "MasterPalette", "StopColumn"].includes(a.type) ? [a] : [];
  });
}

function strip(control: Control): Control {
  const rest = { ...control };
  delete rest.press;
  delete rest.release;
  delete rest.latch;
  delete rest.link;
  delete rest.targets;
  delete rest.behaviour;
  delete rest.sends;
  return rest;
}

/**
 * A button with targets and one behaviour as action lists that act as before;
 * any other control, and a colour row, as it is.
 */
// @req FR-1054
export function toActions(control: Control): Control {
  const targets = linksOf(control);
  if (
    control.kind !== "Button" ||
    hasActions(control) ||
    (targets.length === 0 && !control.behaviour) ||
    targets[0]?.type === "Palette"
  ) {
    return control;
  }
  const behaviour = legacyBehaviour(control);
  const flash = behaviour === "Flash";
  const press: Action[] = flash ? [{ type: "FlashSwitch" }] : [];
  const inert: Link[] = [];
  for (const target of targets) {
    const send =
      target.type === "Channel"
        ? control.sends?.find((s) => s.target === channelKey(target.universe, target.channel))
        : undefined;
    const action = flash ? flashAction(target, send?.amount ?? 100) : goAction(target);
    if (!action) inert.push(target);
    else if (action.type !== "FlashSwitch") press.push(action);
  }
  const out: Control = strip(control);
  if (press.length > 0) out.press = press;
  if (inert.length > 0) out.targets = inert;
  if (behaviour === "Toggle") {
    out.latch = true;
    const release = releaseOfToggle(press);
    if (release.length > 0) out.release = release;
  }
  return out;
}

/** The target an action names, for labels, colours and the lists of the properties. */
export function actionLink(action: Action): Link | null {
  switch (action.type) {
    case "RecallScene":
    case "FlashScene":
      return { type: "Scene", name: action.name };
    case "StartEffect":
    case "ToggleEffect":
    case "FlashEffect":
      return { type: "Effect", name: action.name };
    case "FlashGroup":
      return { type: "Group", name: action.group };
    case "FlashFixture":
      return { type: "Fixture", fixture: action.fixture };
    case "FlashFixtures":
      return { type: "Flash", target: { type: "Fixtures", fixtures: action.fixtures } };
    case "FlashChannel":
      return { type: "Channel", universe: action.universe, channel: action.channel };
    case "Function":
      return { type: "Function", function: action.function };
    case "Blackout":
    case "Freeze":
      return { type: action.type };
    case "MasterPalette":
      return { type: "MasterPalette", palette: action.palette, change: action.change };
    case "LaunchClip":
      return { type: "Clip", column: action.column, scene: action.scene };
    case "LaunchRow":
      return { type: "Row", scene: action.scene };
    case "StopColumn":
      return { type: "StopColumn", column: action.column };
    default:
      return null;
  }
}

/** The behaviour the lists of a button amount to. */
function behaviourOfLists(control: Control): Behaviour {
  if (control.latch) return "Toggle";
  if (control.press?.some(isFlashAction)) return "Flash";
  if (control.press?.[0]?.type === "MasterPalette") return "Palette";
  return "Go";
}

/** The behaviour of a button, however it is written. */
export function buttonBehaviour(control: Control): Behaviour {
  return hasActions(control) ? behaviourOfLists(control) : legacyBehaviour(control);
}

/** The targets the press list of a button names, each once, then those that do nothing. */
// @req FR-1050
export function actionTargets(control: Control): Link[] {
  const targets: Link[] = [];
  for (const action of control.press ?? []) {
    const link = actionLink(action);
    if (link && !targets.some((t) => same(t, link))) targets.push(link);
  }
  return [...targets, ...(control.targets ?? [])];
}

/** The levels of the flashed channels, as the send amounts of a button (FR-424). */
export function actionSends(control: Control): TargetSend[] {
  return (control.press ?? []).flatMap((a) =>
    a.type === "FlashChannel" && a.level < 100
      ? [{ target: channelKey(a.universe, a.channel), amount: a.level }]
      : [],
  );
}

/** The same value with the keys of every object sorted. */
function canon(value: unknown): string {
  return JSON.stringify(value, (_, v: unknown) =>
    v && typeof v === "object" && !Array.isArray(v)
      ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => a.localeCompare(b)))
      : v,
  );
}

const same = (a: unknown, b: unknown) => canon(a) === canon(b);

/**
 * The button with these targets, as a drop or the connection matrix sets
 * them: the actions of a target that is gone are taken from both lists, a new
 * target gets its action at the end of the press list; other actions stay.
 */
// @req FR-1054, FR-1070
export function withTargets(control: Control, targets: Link[]): Control {
  // A colour row has no lists.
  if (targets[0]?.type === "Palette" && !hasActions(control)) return { ...control, targets };
  const from = toActions(control);
  const before = actionTargets(from);
  const has = (list: Link[], link: Link) => list.some((l) => same(l, link));
  const gone = before.filter((l) => !has(targets, l));
  const keep = (a: Action) => {
    const link = actionLink(a);
    return !link || !has(gone, link);
  };
  const press = (from.press ?? []).filter(keep);
  let release = (from.release ?? []).filter(keep);
  const inert = (from.targets ?? []).filter((l) => !has(gone, l));
  const added = targets.filter((l) => !has(before, l));
  const empty = !hasActions(from) && before.length === 0;
  // As a drop of effects on an empty button did: it toggles them.
  const latch =
    !!from.latch || (empty && added.length > 0 && added.every((l) => l.type === "Effect"));
  // A release list that does what Toggle did is written again from the press list.
  const toggled = latch && same(release, releaseOfToggle(press));
  const flash = behaviourOfLists(from) === "Flash";
  for (const link of added) {
    // A group or fixture can only be flashed by a button.
    const action = (flash ? null : goAction(link)) ?? flashAction(link, 100);
    if (!action || action.type === "FlashSwitch") {
      inert.push(link);
      continue;
    }
    press.push(action);
    if (latch && !toggled && action.type === "StartEffect") {
      release.push({ type: "StopEffect", name: action.name });
    }
  }
  if (toggled) release = releaseOfToggle(press).filter((a) => !isFlashAction(a));
  const out: Control = { ...strip(from), press, release };
  if (latch) out.latch = true;
  if (inert.length > 0) out.targets = inert;
  if (press.length === 0) delete out.press;
  if (release.length === 0) delete out.release;
  return out;
}

/** Every target and action target of a control, both lists, for "who uses this". */
export function usedLinks(control: Control): Link[] {
  const actions = [...(control.press ?? []), ...(control.release ?? [])];
  return [
    ...(control.link ? [control.link] : []),
    ...(control.targets ?? []),
    ...actions.flatMap((a) => {
      if (a.type === "StopEffect" || a.type === "RestartEffect") {
        return [{ type: "Effect", name: a.name } as Link];
      }
      if (a.type === "EffectSpeed" || a.type === "EffectSize") {
        return [{ type: "Effect", name: a.name } as Link];
      }
      if (a.type === "SetChannel") return [a.target];
      const link = actionLink(a);
      return link ? [link] : [];
    }),
  ];
}

/** Whether linking a Switch input makes this button a Toggle: it is neither Flash nor Toggle. */
export function takesToggle(control: Control): boolean {
  const behaviour = hasActions(control) ? behaviourOfLists(control) : control.behaviour;
  return control.kind === "Button" && behaviour !== "Flash" && behaviour !== "Toggle";
}

/** The button as a Toggle, or with action lists as a Latch button (FR-846). */
export function asToggle(control: Control): Control {
  if (!hasActions(control)) return { ...control, behaviour: "Toggle" };
  const release = control.release?.length ? control.release : releaseOfToggle(control.press ?? []);
  return { ...control, latch: true, ...(release.length > 0 ? { release } : {}) };
}
