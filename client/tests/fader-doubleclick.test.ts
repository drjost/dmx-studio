// Double-click and double-tap set a fader to 100 % (US-908, FR-1630).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ControlPages from "../src/ControlPages.svelte";
import FixtureProperties from "../src/FixtureProperties.svelte";
import GroupMixer from "../src/GroupMixer.svelte";
import Masters from "../src/Masters.svelte";
import SignalFlowByControl from "../src/SignalFlowByControl.svelte";
import LiveControl from "../src/components/LiveControl.svelte";
import PhoneChannels from "../src/phone/PhoneChannels.svelte";
import PhoneControl from "../src/phone/PhoneControl.svelte";
import ChannelsScreen from "../src/screens/ChannelsScreen.svelte";
import { forgetSearches } from "../src/lib/viewbar";
import type { ChannelsReport } from "../src/protocol/ChannelsReport";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { State } from "../src/protocol/State";
import { desk, flows } from "./fixtures/bycontrol";
import { button, click, must, text } from "./fixtures/dom";
import { flowShow } from "./fixtures/flow";
import { show } from "./fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;
let sent: ClientMessage[] = [];
const send = (m: ClientMessage) => void sent.push(m);

beforeEach(() => {
  vi.useFakeTimers({
    toFake: ["Date", "performance", "setTimeout", "clearTimeout", "setInterval", "clearInterval"],
  });
  // jsdom knows no active pointer for an event made by a test.
  HTMLElement.prototype.setPointerCapture = () => {};
  HTMLElement.prototype.releasePointerCapture = () => {};
  localStorage.clear();
  forgetSearches();
});
afterEach(async () => {
  await close();
  vi.useRealTimers();
  Reflect.deleteProperty(HTMLElement.prototype, "setPointerCapture");
  Reflect.deleteProperty(HTMLElement.prototype, "releasePointerCapture");
});

async function close() {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
  sent = [];
}

function render(component: unknown, props: Record<string, unknown>) {
  mounted = mount(component as Component<Record<string, unknown>>, {
    target: document.body,
    props,
  });
  flushSync();
}

const find = (selector: string) => must(document.querySelector<HTMLInputElement>(selector));

// ---------------------------------------------------------------- gestures

interface Point {
  x: number;
  y: number;
  touch?: boolean;
  /** The pointer; a second finger has another one. */
  id?: number;
}

/** A pointer or mouse event as a browser dispatches it, at the fake time. */
function fire(target: Element, type: string, at: Point, detail = 1) {
  const event = new MouseEvent(type, {
    bubbles: true,
    cancelable: true,
    button: 0,
    buttons: /down|move/.test(type) ? 1 : 0,
    clientX: at.x,
    clientY: at.y,
    screenX: at.x,
    screenY: at.y,
    detail,
  });
  Object.defineProperties(event, {
    pointerId: { value: at.id ?? 1 },
    pointerType: { value: at.touch ? "touch" : "mouse" },
    isPrimary: { value: (at.id ?? 1) === 1 },
    timeStamp: { value: performance.now() },
  });
  target.dispatchEvent(event);
  flushSync();
}

/** A press and release without moving. */
function press(target: Element, at: Point, detail = 1) {
  fire(target, "pointerdown", at, detail);
  fire(target, "mousedown", at, detail);
  fire(target, "pointerup", at, detail);
  fire(target, "mouseup", at, detail);
  fire(target, "click", at, detail);
}

const START = { x: 100, y: 100 };

/** Two presses `gap` ms and `apart` pixels from each other; a browser reports a near pair. */
function twice(target: Element, { gap = 150, apart = 0, touch = false } = {}) {
  press(target, { ...START, touch });
  vi.advanceTimersByTime(gap);
  const second = { x: START.x + apart, y: START.y, touch };
  press(target, second, 2);
  if (!touch && gap <= 500 && apart <= 4) fire(target, "dblclick", second, 2);
  vi.advanceTimersByTime(20);
  flushSync();
}

function set(input: HTMLInputElement, value: string) {
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}

/** A press that moves the fader from START 60 pixels up and leaves it at `value`. */
function drag(input: HTMLInputElement, value: string) {
  const end = { x: START.x, y: START.y - 60 };
  fire(input, "pointerdown", START);
  fire(input, "mousedown", START);
  vi.advanceTimersByTime(30);
  fire(input, "pointermove", end);
  fire(input, "mousemove", end);
  set(input, value);
  fire(input, "pointerup", end);
  fire(input, "mouseup", end);
  input.dispatchEvent(new Event("change", { bubbles: true }));
  fire(input, "click", end);
}

/** A press held `ms` that moves `move` pixels up and, if given, leaves the fader at `value`. */
function hold(input: HTMLInputElement, at: Point, { ms = 30, move = 0, value = "" } = {}) {
  const end = { ...at, y: at.y - move };
  fire(input, "pointerdown", at);
  fire(input, "mousedown", at);
  vi.advanceTimersByTime(ms);
  if (move) {
    fire(input, "pointermove", end);
    fire(input, "mousemove", end);
  }
  if (value) set(input, value);
  fire(input, "pointerup", end);
  fire(input, "mouseup", end);
  if (value) input.dispatchEvent(new Event("change", { bubbles: true }));
  fire(input, "click", end);
}

/** Two fingers on one fader: the second lands while the first is down. */
function twoFingers(input: HTMLInputElement) {
  const first = { ...START, touch: true, id: 1 };
  const second = { x: START.x + 5, y: START.y, touch: true, id: 2 };
  fire(input, "pointerdown", first);
  vi.advanceTimersByTime(20);
  fire(input, "pointerdown", second);
  vi.advanceTimersByTime(40);
  fire(input, "pointerup", first);
  fire(input, "pointerup", second);
}

// ---------------------------------------------------------------- the faders

interface Case {
  name: string;
  open: () => HTMLInputElement | Promise<HTMLInputElement>;
  /** The value of the input that stands for 100 %. */
  full: string;
}

const pars = { type: "Group" as const, name: "Pars" };
const cell = { x: 1, y: 1, w: 1, h: 3 };
const level: Control = {
  ...cell,
  name: "Front",
  kind: "Fader",
  rows: [{ target: pars, drive: { to: "Attribute", attribute: "Intensity" }, send: 100 }],
};
const speed: Control = {
  ...cell,
  name: "Pace",
  kind: "Fader",
  behaviour: "Speed",
  targets: [{ type: "Effect", name: "Strobe" }],
};
const speedRows: Control = {
  ...cell,
  name: "Rows pace",
  kind: "Fader",
  rows: [{ target: { type: "Effect", name: "Strobe" }, drive: { to: "Speed" }, send: 100 }],
};
const size: Control = { ...speed, name: "Width", behaviour: "Size" };
const mixer: Control = { ...cell, name: "Mix", kind: "ColourMixer", targets: [pars] };

function live(control: Control, at: number, component: unknown = LiveControl) {
  render(component, {
    control,
    show: show({
      control_levels: [{ control: control.name, level: at }],
      layouts: [{ name: "Desk", columns: 8, rows: 6, pages: [{ name: "A", controls: [control] }] }],
    }),
    selection: [],
    send,
  });
}

function liveFader(control: Control, at: number, component?: unknown) {
  live(control, at, component);
  return find('input[type="range"]');
}

function masters(place: string, label = "Grand master") {
  render(Masters, { show: show({ grand_master: 40, speed_master: 160 }), send, place });
  return find(`input[aria-label="${label}"]`);
}

/** The group "Front wash" with a group fader at `hand`. */
const groupShow = (hand: number): State =>
  flowShow({
    group_channels: [
      {
        group: "Front wash",
        channels: [
          {
            name: "Intensity",
            kind: "Automatic",
            changed: false,
            attribute: "Intensity",
            routes: [{ fixture: 1, attribute: "Intensity", scale: 100, invert: false }],
            processing: { limit: 60, curve: "Linear", strength: 0, smooth_ms: 0 },
          },
        ],
        offered: [],
      },
    ],
    group_hand: [{ group: "Front wash", channel: "Intensity", level: hand }],
  } as Partial<State>);

const channelsReport = (): ChannelsReport => {
  const values = new Array<number>(512).fill(0);
  values[20] = 69;
  return { universe: 1, before: values, output: values, sources: [] };
};

const context = (state: State, selection: number[] = []) => ({
  show: state,
  send,
  layout: "wide",
  width: 1440,
  height: 900,
  panels: "side",
  selection,
  select: () => {},
  open: () => {},
  flow: undefined,
  channels: channelsReport(),
  connected: true,
});

function channels(selector: string, selection: number[] = []) {
  render(ChannelsScreen, { ctx: context(groupShow(40), selection) });
  return find(selector);
}

function groupMixer() {
  render(GroupMixer, { show: groupShow(40), send });
  for (const name of [/channels?$/, /^Intensity/]) {
    must([...document.querySelectorAll("button")].find((b) => name.test(text(b)))).click();
    flushSync();
  }
}

function selectedFixtures() {
  render(ChannelsScreen, { ctx: context(groupShow(40), [1]) });
  const bar = must(document.querySelector(".viewbar"));
  if (![...bar.querySelectorAll("button")].some((b) => text(b) === "Group mixer")) {
    click("More actions", bar);
  }
  button("Group mixer").click();
  flushSync();
  const row = [...document.querySelectorAll(".selrow")].find((r) => text(r).includes("Intensity"));
  return must(must(row).querySelector("input"));
}

function quickIntensity() {
  render(FixtureProperties, {
    show: groupShow(40),
    id: 1,
    mode: "side",
    send,
    onsetup: () => {},
    onclose: () => {},
  });
  const field = [...document.querySelectorAll("label.field")].find((l) =>
    text(l).startsWith("Intensity"),
  );
  return must(must(field).querySelector("input"));
}

function byControl() {
  render(SignalFlowByControl, {
    show: desk(),
    send,
    report: { query: { Fixtures: { fixtures: [1, 2, 3] } }, fixtures: flows() },
    connected: true,
  });
  return find('input[aria-label="Level of Fader 1"]');
}

function phoneChannel() {
  render(PhoneChannels, { ctx: { ...context(flowShow()), layout: "phone" } });
  return find('input[aria-label="Wash 1 Intensity"]');
}

const wide: Case[] = [
  { name: "a Live fader", open: () => liveFader(level, 40), full: "100" },
  { name: "a speed fader that goes to 200 %", open: () => liveFader(speed, 150), full: "100" },
  // With rows the whole travel is 0 to 200 %, so 100 % stands in the middle.
  { name: "a speed fader with rows", open: () => liveFader(speedRows, 80), full: "50" },
  { name: "a size fader", open: () => liveFader(size, 40), full: "100" },
  {
    name: "a colour mixer fader",
    open: () => {
      live(mixer, 0);
      return find('input[aria-label="Red"]');
    },
    full: "255",
  },
  { name: "the grand master in the top bar", open: () => masters("top"), full: "100" },
  { name: "the grand master of the Live strip", open: () => masters("strip"), full: "100" },
  { name: "the speed master", open: () => masters("strip", "Speed master"), full: "100" },
  {
    name: "a group fader of Channels",
    open: () => channels('input[aria-label="Front wash › Intensity"]'),
    full: "255",
  },
  {
    name: "a channel fader of Channels",
    open: () => channels('input[aria-label="Channel 21 Intensity"]'),
    full: "255",
  },
  {
    name: "a group fader of the group mixer",
    open: () => {
      groupMixer();
      return find(".byhand input");
    },
    full: "100",
  },
  { name: "a fader of the selected fixtures", open: selectedFixtures, full: "100" },
  { name: "the intensity fader of the fixture properties", open: quickIntensity, full: "100" },
  { name: "a fader of Signal flow", open: byControl, full: "100" },
];

const phone: Case[] = [
  { name: "a Live fader", open: () => liveFader(level, 40, PhoneControl), full: "100" },
  { name: "the grand master of the masters bar", open: () => masters("bar"), full: "100" },
  { name: "the grand master on a sideways phone", open: () => masters("right"), full: "100" },
  { name: "a channel fader of Channels", open: phoneChannel, full: "255" },
];

/** What the fader sends when it is set to `full` by hand. */
async function byHand(c: Case) {
  const input = await c.open();
  sent = [];
  set(input, c.full);
  const messages = [...sent];
  expect(messages.length).toBeGreaterThan(0);
  await close();
  return messages;
}

/** The last messages sent, as many and of the kinds of `like`. */
const lastLike = (like: ClientMessage[]) =>
  sent.filter((m) => like.some((l) => l.type === m.type)).slice(-like.length);

async function setsFull(c: Case, gesture: (input: HTMLInputElement) => void) {
  const full = await byHand(c);
  const input = await c.open();
  expect(input.value).not.toBe(c.full);
  sent = [];
  gesture(input);
  expect(lastLike(full)).toEqual(full);
}

describe("a double-click", () => {
  // @req US-908, FR-1630
  it.each(wide)("sets $name to 100 %", async (c) => {
    await setsFull(c, (input) => twice(input));
  });

  // @req US-908, FR-1630
  it("shows 100 % on the Live fader at once", () => {
    const input = liveFader(level, 40);
    twice(input);
    expect(input.value).toBe("100");
    expect(text(document.querySelector(".val"))).toBe("100%");
  });

  // @req US-908, FR-1630
  it("counts two presses 390 ms and 4 pixels apart", async () => {
    await setsFull(must(wide[0]), (input) => twice(input, { gap: 390, apart: 4 }));
  });
});

describe("a double-tap", () => {
  // @req US-908, FR-1630
  it.each(phone)("sets $name to 100 %", async (c) => {
    await setsFull(c, (input) => twice(input, { touch: true }));
  });

  // @req US-908, FR-1630
  it("counts two taps 390 ms and 19 pixels apart", async () => {
    await setsFull(must(phone[0]), (input) => twice(input, { gap: 390, apart: 19, touch: true }));
  });
});

describe("what is no double-tap", () => {
  const still = (input: HTMLInputElement, value: string) => {
    expect(input.value).toBe(value);
    expect(sent.flatMap((m) => (m.type === "SetControlLevel" ? [m.level] : []))).not.toContain(100);
  };

  // @req US-908, FR-1630
  it("leaves a fader that is dragged twice within a second where it was left", () => {
    const input = liveFader(level, 40);
    drag(input, "70");
    vi.advanceTimersByTime(200);
    drag(input, "60");
    vi.advanceTimersByTime(20);
    still(input, "60");
  });

  // @req US-908, FR-1630
  it("does not take a drag and then a tap", () => {
    const input = liveFader(level, 40);
    drag(input, "70");
    vi.advanceTimersByTime(100);
    press(input, START);
    vi.advanceTimersByTime(20);
    still(input, "70");
  });

  // @req US-908, FR-1630
  it.each([
    { name: "450 ms apart", gap: 450, apart: 0 },
    { name: "30 pixels apart", gap: 150, apart: 30 },
  ])("does not take two presses $name", async ({ gap, apart }) => {
    for (const touch of [false, true]) {
      const input = liveFader(level, 40);
      twice(input, { gap, apart, touch });
      still(input, "40");
      expect(sent).toEqual([]);
      await close();
    }
  });
});

describe("a press that drags the fader or is held", () => {
  const faders = [
    { name: "a Live fader", open: () => liveFader(level, 40) },
    { name: "the grand master", open: () => masters("strip") },
  ];
  const nudges = faders.flatMap((f) => [3, 8].map((move) => ({ ...f, move })));

  // @req US-908, FR-1630
  it.each(nudges)("leaves $name where two mouse drags of $move px put it", ({ open, move }) => {
    const input = open();
    hold(input, START, { move, value: "41" });
    vi.advanceTimersByTime(100);
    hold(input, { x: START.x, y: START.y - move }, { move, value: "42" });
    vi.advanceTimersByTime(20);
    expect(input.value).toBe("42");
  });

  // @req US-908, FR-1630
  it.each(faders)("leaves $name where two finger drags of 12 px put it", ({ open }) => {
    const input = open();
    hold(input, { ...START, touch: true }, { move: 12, value: "41" });
    vi.advanceTimersByTime(100);
    hold(input, { x: START.x, y: START.y - 12, touch: true }, { move: 12, value: "42" });
    vi.advanceTimersByTime(20);
    expect(input.value).toBe("42");
  });

  // @req FR-1630
  it("starts the count anew after a press that the browser cancels", () => {
    const input = liveFader(level, 40);
    const at = { ...START, touch: true };
    press(input, at);
    vi.advanceTimersByTime(50);
    fire(input, "pointerdown", at);
    vi.advanceTimersByTime(30);
    fire(input, "pointercancel", at);
    vi.advanceTimersByTime(50);
    press(input, at);
    vi.advanceTimersByTime(20);
    expect(input.value).toBe("40");
    expect(sent).toEqual([]);

    vi.advanceTimersByTime(500);
    twice(input, { touch: true });
    expect(input.value).toBe("100");
  });

  // @req US-908, FR-1630
  it.each([
    { pointer: "mouse", touch: false },
    { pointer: "finger", touch: true },
  ])("does not take a tap and then a $pointer correction held 1 s", ({ touch }) => {
    const input = liveFader(level, 40);
    press(input, { ...START, touch });
    vi.advanceTimersByTime(100);
    hold(input, { ...START, touch }, { ms: 1000, move: 5, value: "45" });
    vi.advanceTimersByTime(20);
    expect(input.value).toBe("45");
  });

  // @req FR-1630
  it.each([
    { which: "first", first: 350, second: 30 },
    { which: "second", first: 30, second: 350 },
  ])("does not take a $which press held 350 ms", ({ first, second }) => {
    const input = liveFader(level, 40);
    hold(input, START, { ms: first });
    vi.advanceTimersByTime(20);
    hold(input, START, { ms: second });
    vi.advanceTimersByTime(20);
    expect(input.value).toBe("40");
    expect(sent).toEqual([]);
  });

  // @req FR-1630
  it("does not take two fingers on one fader twice", () => {
    const input = liveFader(level, 40);
    twoFingers(input);
    vi.advanceTimersByTime(100);
    twoFingers(input);
    vi.advanceTimersByTime(20);
    expect(input.value).toBe("40");
    expect(sent).toEqual([]);
  });

  // @req US-908, FR-1630
  it.each([
    { pointer: "finger", touch: true, move: 6 },
    { pointer: "mouse", touch: false, move: 1 },
  ])("still counts two $pointer presses that move $move px", ({ touch, move }) => {
    const input = liveFader(level, 40);
    hold(input, { ...START, touch }, { ms: 80, move });
    vi.advanceTimersByTime(100);
    hold(input, { ...START, touch }, { ms: 80, move });
    vi.advanceTimersByTime(20);
    expect(input.value).toBe("100");
  });
});

describe("what a double-click does not change", () => {
  // @req US-908, FR-1630
  it("keeps the value of a knob", () => {
    live({ ...level, kind: "Knob" }, 20);
    const dial = must(document.querySelector('.live.Knob .frame[role="slider"]'));
    sent = [];
    twice(dial);
    expect(dial.getAttribute("aria-valuenow")).toBe("20");
    expect(sent).toEqual([]);
  });

  // @req FR-1630
  it("keeps the position of the crossfader", () => {
    live({ name: "X", kind: "Crossfader", x: 1, y: 1, w: 3, h: 1 }, 30);
    const input = find('input[aria-label^="Crossfade"]');
    const before = input.value;
    sent = [];
    twice(input);
    expect(input.value).toBe(before);
    expect(sent).toEqual([]);
  });

  // @req FR-1630
  it("keeps the value of a slider of settings", () => {
    groupMixer();
    const label = [...document.querySelectorAll("label.fader")].find((l) =>
      text(l).startsWith("Limit"),
    );
    const limit = must(must(label).querySelector("input"));
    sent = [];
    twice(limit);
    expect(limit.value).toBe("60");
    expect(sent).toEqual([]);
  });

  // @req FR-1630, FR-389
  it("sends nothing in the edit mode of Live", () => {
    render(ControlPages, {
      show: show({
        control_levels: [{ control: level.name, level: 40 }],
        layouts: [{ name: "Desk", columns: 8, rows: 6, pages: [{ name: "A", controls: [level] }] }],
      }),
      selection: [],
      send,
    });
    must(document.querySelector('[aria-label="Hold to edit this page"]')).dispatchEvent(
      new MouseEvent("pointerdown", { bubbles: true }),
    );
    vi.advanceTimersByTime(700);
    flushSync();
    // The button over the preview takes what the pointer does.
    const pick = must(document.querySelector(".control .pick"));
    sent = [];
    twice(pick);
    twice(pick, { touch: true });
    expect(sent).toEqual([]);
    expect(find('.preview input[type="range"]').value).toBe("40");
  });
});
