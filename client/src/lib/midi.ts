// MIDI controllers through Web MIDI in the browser (ADR-0078): reading the
// messages of buttons and faders, assigning them to functions and sending
// the linked function as the normal command, as an on-screen control with
// the same target does. The links live in the show on the server. Free of the
// DOM; the browser's MIDI access object is passed in.
import { slotNotices } from "./messages.svelte";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { Link } from "../protocol/Link";
import type { MidiInput } from "../protocol/MidiInput";
import type { MidiKind } from "../protocol/MidiKind";
import type { MidiLink } from "../protocol/MidiLink";
import type { State } from "../protocol/State";
import {
  batched,
  levelMessages,
  pagesOf,
  positionMessage,
  pressMessages,
  releaseMessages,
} from "./controls";
import { drivenByRows } from "./rows";
import { requestPage } from "./navigate";
import { DEFAULT_CHANGE } from "./palettes";
import { labelOf, PAGE_FUNCTIONS, STATE_FUNCTIONS, targetsOf } from "./pages";

/** A message of a button or fader: value 0 to 127; note off has 0. */
export interface MidiEvent {
  kind: MidiKind;
  channel: number;
  number: number;
  value: number;
}

/** The part of a Web MIDI input port this module uses. */
export interface MidiPort {
  id: string;
  name?: string | null;
  state?: string;
  onmidimessage: ((event: { data: Uint8Array | null }) => void) | null;
}

/** The part of the Web MIDI access object this module uses. */
export interface MidiAccess {
  inputs: { forEach(fn: (port: MidiPort) => void): void };
  onstatechange: ((event: { port?: { type?: string } | null }) => void) | null;
}

/**
 * The button or fader message in raw MIDI bytes: note on, note off (also
 * note on with velocity 0) and control change; none for other messages.
 */
// @req FR-031, FR-032
export function parseMidi(data: ArrayLike<number> | null): MidiEvent | null {
  if (!data || data.length < 3) return null;
  const status = data[0] ?? 0;
  const kind = status & 0xf0;
  const channel = (status & 0x0f) + 1;
  const number = (data[1] ?? 0) & 0x7f;
  const value = (data[2] ?? 0) & 0x7f;
  if (kind === 0x90) return { kind: "Note", channel, number, value };
  if (kind === 0x80) return { kind: "Note", channel, number, value: 0 };
  if (kind === 0xb0) return { kind: "ControlChange", channel, number, value };
  return null;
}

/** The input a message of the controller `device` comes from. */
export function inputOf(device: string, event: MidiEvent): MidiInput {
  return { device, kind: event.kind, channel: event.channel, number: event.number };
}

export function sameInput(a: MidiInput, b: MidiInput): boolean {
  return (
    a.device === b.device && a.kind === b.kind && a.channel === b.channel && a.number === b.number
  );
}

/** A name for an input, e.g. "nanoKONTROL2 · CC 7 · ch 1". */
export function inputName(input: MidiInput): string {
  const what = input.kind === "Note" ? `note ${input.number}` : `CC ${input.number}`;
  return `${input.device} · ${what} · ch ${input.channel}`;
}

/** Whether a function takes the value of a fader rather than a press (ADR-0078). */
export function isFader(link: Link, kind: MidiKind): boolean {
  switch (link.type) {
    case "Attribute":
    case "Crossfader":
    case "GroupChannel":
    case "Channel":
      return true;
    case "Group":
    case "Fixture":
      return kind === "ControlChange";
    default:
      return false;
  }
}

/** Whether the message holds a button down: note on, or a value of 64 or more. */
export function isDown(event: MidiEvent): boolean {
  return event.kind === "Note" ? event.value > 0 : event.value >= 64;
}

/** The value 0 to 127 as a level of 0 to 100%. */
export function levelOf(value: number): number {
  return Math.round((value / 127) * 1000) / 10;
}

/** The on-screen control that acts as the MIDI input does. */
function controlFor(link: Link, event: MidiEvent, input: MidiInput): Control {
  const fader = isFader(link, event.kind);
  return {
    name: `MIDI ${inputName(input)}`,
    kind: fader ? "Fader" : "Button",
    x: 1,
    y: 1,
    w: 1,
    h: 1,
    targets: [link],
  };
}

/** The Live button a MIDI button is linked to, if it still exists. */
function liveButton(link: Link, show: State): Control | undefined {
  if (link.type !== "Button") return undefined;
  return show.layouts
    .find((l) => l.name === link.layout)
    ?.pages.flatMap((p) => p.controls)
    .find((c) => c.kind === "Button" && c.name === link.control);
}

/**
 * The messages a linked input sends: a fader function the value as a level;
 * a button function on press what an on-screen button with this target
 * sends, on release the end of a flash (FR-032, FR-213, FR-818); a button
 * linked to a Live button runs its press and release lists (FR-1069). `wasDown`
 * says whether the button was held before this message.
 */
// @req FR-032, FR-213, FR-818, FR-1069
export function midiMessages(
  link: MidiLink,
  event: MidiEvent,
  wasDown: boolean,
  show: State,
  selection: number[],
): ClientMessage[] {
  const target = link.link;
  const down = isDown(event);
  if (target.type === "Button") {
    const button = liveButton(target, show);
    if (!button || down === wasDown) return [];
    return batched(
      down ? pressMessages(button, show, selection) : releaseMessages(button, show, selection),
    );
  }
  const scene =
    target.type === "Scene"
      ? target.name
      : target.type === "Flash" && target.target.type === "Scene"
        ? target.target.name
        : null;
  if (scene !== null && !show.scenes.some((s) => s.name === scene)) return [];
  const control = controlFor(target, event, link.input);
  if (control.kind === "Fader") {
    const level = levelOf(event.value);
    // @req FR-1588
    if (drivenByRows(control)) return [positionMessage(control, level)];
    return levelMessages(control, show, selection, level);
  }
  if (down && !wasDown) return pressMessages(control, show, selection);
  if (!down && wasDown) return releaseMessages(control, show, selection);
  return [];
}

/** Where a device keeps whether it uses MIDI. */
export const MIDI_KEY = "dmx-studio.midi";

/** What a control linked for one session does with its position. */
interface Learned {
  name: string;
  apply: (share: number) => void;
}

/**
 * Picks up MIDI faders without motor after a recall (FR-1124): a fader whose
 * function a recalled control also drives is ignored until it is moved
 * through the level of that control.
 */
// @req FR-1124
export class Pickup {
  private inputs = new Map<string, { last: number; stamp: string; caught: boolean }>();

  /** Whether the message of the fader `key` at `value` percent takes effect. */
  passes(key: string, link: Link, value: number, show: State): boolean {
    const level = recalledLevel(link, show);
    const before = this.inputs.get(key);
    if (level === undefined) {
      this.inputs.set(key, { last: value, stamp: "", caught: true });
      return true;
    }
    const stamp = `${show.current_scene ?? ""}|${level}`;
    const state = before?.stamp === stamp ? before : undefined;
    const last = before?.last;
    const caught =
      (state?.caught ?? false) ||
      Math.abs(value - level) <= 1 ||
      (last !== undefined && (last - level) * (value - level) < 0);
    this.inputs.set(key, { last: value, stamp, caught });
    return caught;
  }

  /** A new recall: every fader has to be picked up again. */
  reset(): void {
    for (const state of this.inputs.values()) state.stamp = "";
  }
}

/** The level a recall gave a control that drives `link`, if one did. */
function recalledLevel(link: Link, show: State): number | undefined {
  const wanted = JSON.stringify(link);
  const names = show.recalled_controls ?? [];
  const control = (show.layouts ?? [])
    .flatMap((l) => l.pages.flatMap((p) => p.controls))
    .find((c) => names.includes(c.name) && targetsOf(c).some((t) => JSON.stringify(t) === wanted));
  return show.control_levels?.find((c) => c.control === control?.name)?.level;
}

/**
 * Reads every connected controller, also one connected later (FR-033), and
 * either links the next moved button or fader to the function being
 * assigned (FR-031) or sends what its linked function sends (FR-032).
 */
export class MidiRouter {
  private show: State | undefined;
  private selection: number[] = [];
  private held = new Set<string>();
  private readonly pickup = new Pickup();
  private assigned: string | null = null;
  private access: MidiAccess | undefined;
  /** The controls linked to a test slider, by input, for this session only. */
  private session = new Map<string, Learned>();
  private waiting: Learned | null = null;
  /** The function being assigned; the next moved input is linked to it. */
  assigning: Link | null = null;
  /** The input that was moved last, for the operator to see that MIDI arrives. */
  last: MidiInput | null = null;

  constructor(
    private readonly send: (message: ClientMessage) => void,
    private readonly changed: () => void = () => {},
  ) {}

  /** The show and the selected fixtures the next message acts on. */
  update(show: State, selection: number[]): void {
    // @req FR-1124
    if ((show.scene_fading_ms ?? 0) > (this.show?.scene_fading_ms ?? 0)) this.pickup.reset();
    this.show = show;
    this.selection = selection;
  }

  /** Starts reading the controllers of `access`, now and when they are connected. */
  // @req FR-033
  attach(access: MidiAccess): void {
    this.access = access;
    const listen = () => {
      access.inputs.forEach((port) => {
        port.onmidimessage = (e) => this.receive(port.name ?? port.id, e.data);
      });
      this.changed();
    };
    access.onstatechange = (e) => {
      if (e.port?.type !== undefined && e.port.type !== "input") return;
      // A controller that was unplugged holds no button any more.
      this.held.clear();
      listen();
    };
    listen();
  }

  /** Whether MIDI was opened on this device. */
  get attached(): boolean {
    return this.access !== undefined;
  }

  /** The names of the connected controllers. */
  devices(): string[] {
    const names: string[] = [];
    this.access?.inputs.forEach((port) => {
      if (port.state !== "disconnected") names.push(port.name ?? port.id);
    });
    return names;
  }

  /** Starts assigning `link` to the next moved input, or stops with `null`. */
  // @req FR-031
  assign(link: Link | null): void {
    this.assigning = link;
    this.changed();
  }

  /**
   * Links the next moved control to `name` until `forget`: its position, 0 to
   * 1, goes to `apply` and nowhere else. Asking again for the name that waits
   * stops waiting.
   */
  // @req FR-825
  learn(name: string, apply: (share: number) => void): void {
    this.waiting = this.waiting?.name === name ? null : { name, apply };
    for (const [input, learned] of this.session) {
      if (learned.name === name) this.session.delete(input);
    }
    this.changed();
  }

  /** The name that waits for a control to be moved. */
  get learning(): string | null {
    return this.waiting?.name ?? null;
  }

  /** The names that have a control linked. */
  learned(): string[] {
    return [...this.session.values()].map((l) => l.name);
  }

  /** Ends the session of `learn`. */
  // @req FR-825
  forget(): void {
    this.waiting = null;
    this.session.clear();
    this.changed();
  }

  /** Handles one message of the controller `device`. */
  receive(device: string, data: ArrayLike<number> | null): void {
    const event = parseMidi(data);
    if (!event) return;
    const input = inputOf(device, event);
    this.last = input;
    const key = JSON.stringify(input);
    const wasDown = this.held.has(key);
    if (isDown(event)) this.held.add(key);
    else this.held.delete(key);
    if (this.assigning) {
      // A release after the press that was assigned is not a new assignment.
      if (!isDown(event) && event.kind === "Note") return;
      this.send({ type: "SetMidiLink", link: { input, link: this.assigning } });
      this.assigning = null;
      this.assigned = key;
      this.changed();
      return;
    }
    // @req FR-825
    if (this.waiting) {
      if (!isDown(event) && event.kind === "Note") return;
      this.session.set(key, this.waiting);
      this.waiting = null;
    }
    const learned = this.session.get(key);
    if (learned) {
      this.changed();
      learned.apply(event.value / 127);
      return;
    }
    this.changed();
    // The release of the button just assigned does nothing.
    if (this.assigned === key) {
      this.assigned = null;
      if (!isDown(event)) return;
    }
    const show = this.show;
    if (!show) return;
    const link = (show.midi_links ?? []).find((l) => sameInput(l.input, input));
    if (!link) return;
    // @req FR-1124
    if (
      isFader(link.link, event.kind) &&
      !this.pickup.passes(key, link.link, levelOf(event.value), show)
    ) {
      return;
    }
    // @req FR-1062, FR-1271, FR-1272: the device that reads the controller
    // changes its page.
    const down = isDown(event);
    const button =
      liveButton(link.link, show) ??
      (link.link.type === "Function" ? controlFor(link.link, event, input) : undefined);
    const pages = button && down !== wasDown ? pagesOf(button, show, down) : [];
    const messages = midiMessages(link, event, wasDown, show, this.selection);
    for (const message of messages) this.send(message);
    // @req FR-1615
    slotNotices(messages, show);
    pages.forEach(requestPage);
  }
}

/** Asks the browser for MIDI; the error text if it has none or refuses. */
export async function openMidi(
  nav: { requestMIDIAccess?: () => Promise<unknown> },
  router: MidiRouter,
): Promise<string | null> {
  if (!nav.requestMIDIAccess) {
    return "This browser has no MIDI. Use Chrome, Edge or Firefox on the computer the controller is plugged into.";
  }
  try {
    router.attach((await nav.requestMIDIAccess()) as MidiAccess);
    return null;
  } catch {
    return "MIDI was refused. Allow MIDI for this page in the browser, or open the page on the server computer (localhost).";
  }
}

/** A function the operator can assign, with the name it shows. */
export interface MidiFunction {
  group: string;
  label: string;
  link: Link;
}

/**
 * The functions offered for assigning (FR-031): blackout and freeze, every
 * scene to recall or fade and to flash, the intensity of every group, the
 * effect instances to start and stop, four crossfaders, and every Live
 * button with its actions.
 */
// @req FR-031, FR-213, FR-818, FR-1069
export function midiFunctions(show: State): MidiFunction[] {
  const list: MidiFunction[] = [
    { group: "Masters", label: "Blackout", link: { type: "Blackout" } },
    { group: "Masters", label: "Freeze", link: { type: "Freeze" } },
    // @req FR-1272
    ...PAGE_FUNCTIONS.map((f): MidiFunction => ({
      group: "Pages",
      label: f.name,
      link: { type: "Function", function: f.function },
    })),
    // @req FR-1412, FR-1421
    ...STATE_FUNCTIONS.map((f): MidiFunction => ({
      group: "Scenes",
      label: f.name,
      link: { type: "Function", function: f.function },
    })),
  ];
  for (const s of show.scenes) {
    list.push({ group: "Scenes", label: s.name, link: { type: "Scene", name: s.name } });
  }
  for (const s of show.scenes) {
    list.push({
      group: "Flash",
      label: `Flash ${s.name}`,
      link: { type: "Flash", target: { type: "Scene", name: s.name } },
    });
  }
  for (const g of show.groups) {
    list.push({
      group: "Groups",
      label: `${g.name} intensity`,
      link: { type: "Attribute", attribute: "Intensity", group: g.name },
    });
    list.push({
      group: "Flash",
      label: `Flash ${g.name}`,
      link: { type: "Flash", target: { type: "Fixtures", fixtures: [...g.fixtures] } },
    });
  }
  for (const i of show.effects?.instances ?? []) {
    list.push({
      group: "Effects",
      label: `Start and stop ${i.name}`,
      link: { type: "Effect", name: i.name },
    });
  }
  for (const number of [1, 2, 3, 4]) {
    list.push({
      group: "Crossfaders",
      label: `Crossfader ${number}`,
      link: { type: "Crossfader", number },
    });
  }
  // @req FR-1069: linked copies are one button.
  const listed = new Set<string>();
  for (const layout of show.layouts ?? []) {
    for (const c of layout.pages.flatMap((p) => p.controls)) {
      // A colour row is no button with actions.
      if (c.kind !== "Button" || targetsOf(c)[0]?.type === "Palette") continue;
      if (c.linked && listed.has(c.name)) continue;
      listed.add(c.name);
      list.push({
        group: "Live buttons",
        label: `${labelOf(c, show)} · ${layout.name}`,
        link: { type: "Button", layout: layout.name, control: c.name },
      });
    }
  }
  // @req FR-950
  for (const p of show.palettes) {
    list.push({
      group: "Palettes",
      label: `Palette ${p.name}`,
      link: {
        type: "MasterPalette",
        palette: p.name,
        change: show.palette_change ?? DEFAULT_CHANGE,
      },
    });
  }
  return list;
}

/** The name a linked function shows. */
export function functionName(link: Link, show: State): string {
  const known = midiFunctions(show).find((f) => JSON.stringify(f.link) === JSON.stringify(link));
  if (known) return known.label;
  switch (link.type) {
    case "Scene":
      return `${link.name} (deleted)`;
    case "Effect":
      return `Start and stop ${link.name}`;
    case "MasterPalette":
      return `Palette ${link.palette}`;
    case "Flash": {
      const target = link.target;
      if (target.type === "Fixtures") return `Flash ${target.fixtures.length} fixtures`;
      if (target.type === "Control") return `Flash ${target.control}`;
      const gone = !show.scenes.some((s) => s.name === target.name);
      return `Flash ${target.name}${gone ? " (deleted)" : ""}`;
    }
    case "Button":
      return `Button ${link.control} (deleted)`;
    // @req FR-1262: offered to no one, but still carried out and removable.
    case "Clip":
      return `Session clip ${link.scene} · ${link.column}`;
    case "Row":
      return `Session row ${link.scene}`;
    case "StopColumn":
      return `Session stop ${link.column}`;
    case "Attribute":
      return link.group ? `${link.group} ${link.attribute.toLowerCase()}` : link.attribute;
    default:
      return link.type;
  }
}

/** Starts MIDI at once when this device used it before (FR-033). */
export async function resumeMidi(
  storage: Pick<Storage, "getItem"> | undefined,
  nav: { requestMIDIAccess?: () => Promise<unknown> },
  router: MidiRouter,
): Promise<string | null> {
  if (storage?.getItem(MIDI_KEY) !== "on") return null;
  return openMidi(nav, router);
}
