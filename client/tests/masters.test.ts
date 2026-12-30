// Masters of output channels in the client: adding and removing them in Signal
// flow and seeing them in the Link panel, By control, Connections and on the
// phone (US-894, US-895; ADR-0185). The protocol types do not know masters yet,
// so they are written as plain objects.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import ControlProperties from "../src/components/ControlProperties.svelte";
import SignalFlow from "../src/SignalFlow.svelte";
import SignalFlowByControl from "../src/SignalFlowByControl.svelte";
import SignalFlowScreen from "../src/screens/SignalFlowScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { flowMasters } from "../src/lib/flowboard";
import { forgetSearches } from "../src/lib/viewbar";
import type { Attribute } from "../src/protocol/Attribute";
import type { Control } from "../src/protocol/Control";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { FlowReport } from "../src/protocol/FlowReport";
import type { Layout } from "../src/protocol/Layout";
import type { State } from "../src/protocol/State";
import { desk, flows } from "./fixtures/bycontrol";
import { all, button, click, must, text } from "./fixtures/dom";
import { channel, source } from "./fixtures/flow";
import { liveProps } from "./fixtures/props.svelte";
import { fixture, show as baseShow } from "./fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
  localStorage.clear();
  forgetSearches();
});

const PARS = [1, 2, 3, 4, 5, 6, 7, 8];
const CHANNELS: Attribute[] = [
  "Intensity",
  "Red",
  "Pan",
  "Tilt",
  "Gobo",
  "Cyan",
  "Magenta",
  "Yellow",
];

const front = { type: "Group", group: "Front PARs" };
const only = (id: number) => ({ type: "Fixture", fixture: id });
const control = (name: string) => ({ from: "Control", control: name });
const master = (name: string, target: object = front, attribute: Attribute = "Intensity") => ({
  input: control(name),
  target,
  attribute,
});

const fader = (name: string, x: number, extra: Partial<Control> = {}): Control => ({
  name,
  kind: "Fader",
  x,
  y: 1,
  w: 1,
  h: 3,
  ...extra,
});

const toFront = (attribute: "Intensity"): Control["rows"] => [
  { target: { type: "Group", name: "Front PARs" }, drive: { to: "Attribute", attribute } },
];

const deskLayout = (): Layout => ({
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: [
    {
      name: "Main",
      controls: [
        fader("Front dim", 1),
        fader("All stage", 2),
        fader("Fill", 3, { rows: toFront("Intensity") }),
      ],
    },
  ],
});

function show(masters: object[] = [], patch: Partial<State> = {}): State {
  return baseShow({
    fixtures: PARS.map((i) => fixture(i, `PAR ${i}`, CHANNELS, 1 + 8 * (i - 1))),
    groups: [{ name: "Front PARs", fixtures: PARS }],
    scenes: [],
    layouts: [deskLayout()],
    control_levels: [
      { control: "Front dim", level: 50 },
      { control: "All stage", level: 80 },
    ],
    masters,
    ...patch,
  } as unknown as Partial<State>);
}

const inputRow = (name: string, percent: number, target: object = front, off?: string) => ({
  kind: "Input",
  input: control(name),
  name,
  percent,
  target,
  ...(off === undefined ? {} : { off }),
});

function channelWith(attribute: Attribute, masters: object[], address = 1): FlowChannel {
  return channel(attribute, address, 80, [source("Fill", "Counts", 80)], {
    masters: masters as unknown as FlowChannel["masters"],
  });
}

function report(intensity: object[] = []): FlowReport {
  return {
    query: { Fixtures: { fixtures: PARS } },
    fixtures: [
      {
        fixture: 1,
        name: "PAR 1",
        channels: CHANNELS.map((a, i) =>
          channelWith(
            a,
            a === "Intensity" ? [...intensity, { kind: "GrandMaster", percent: 100 }] : [],
            1 + i,
          ),
        ),
      },
    ],
  };
}

function flow(state: State = show(), rows: object[] = [], phone = false) {
  localStorage.setItem("dmxstudio.flow.hideUnassigned", "off");
  const send = vi.fn();
  mounted = mount(SignalFlow, {
    target: document.body,
    props: { show: state, send, report: report(rows), connected: true, phone, open: () => {} },
  });
  flushSync();
  return send;
}

const sentMasters = (send: ReturnType<typeof flow>) =>
  send.mock.calls.map((c) => c[0]).filter((m) => m.type !== "WatchFlow");
const section = (name: string) =>
  must(document.querySelector<HTMLElement>(`section[aria-label="PAR 1 · ${name}"]`));
const addButtons = (within: ParentNode) => all("button", within).filter((b) => text(b) === "+ Add");
const dialog = () => must(document.querySelector<HTMLElement>('[role="dialog"]'));
function pressAdd(name: string) {
  const add = addButtons(section(name))[0] as HTMLElement | undefined;
  if (!add) throw new Error(`no + Add on ${name}`);
  add.click();
  flushSync();
}
function inDialog(part: string): HTMLButtonElement {
  const found = all("button", dialog()).find((b) => text(b).includes(part));
  if (!found) throw new Error(`no choice ${part}`);
  return found as HTMLButtonElement;
}
function press(element: HTMLElement) {
  element.click();
  flushSync();
}

describe("MASTERS in Signal flow By fixture", () => {
  // @req US-894, FR-1598
  it("offers + Add on intensity and colour and on no other channel", () => {
    flow();
    for (const name of ["Intensity", "Red"]) {
      expect(addButtons(section(name)), name).toHaveLength(1);
    }
    for (const name of ["Pan", "Tilt", "Gobo", "Cyan", "Magenta", "Yellow"]) {
      expect(addButtons(section(name)), name).toHaveLength(0);
    }
  });

  // @req US-894, FR-1596, FR-1599
  it("adds an input for the whole group, which is chosen at first", () => {
    const send = flow();
    pressAdd("Intensity");
    const scopes = all("button", dialog())
      .map(text)
      .filter((t) => t === "Front PARs · all 8" || t === "Only PAR 1");
    expect(scopes).toEqual(["Front PARs · all 8", "Only PAR 1"]);

    press(inDialog("Front dim"));

    expect(sentMasters(send)).toEqual([{ type: "AddMaster", master: master("Front dim") }]);
  });

  // @req US-894, FR-1599
  it("adds an input for this channel only", () => {
    const send = flow();
    pressAdd("Red");
    press(inDialog("Only PAR 1"));

    press(inDialog("Front dim"));

    expect(sentMasters(send)).toEqual([
      { type: "AddMaster", master: master("Front dim", only(1), "Red") },
    ]);
  });

  // @req US-894, FR-1602
  it("shows the value of each input before connecting it", () => {
    flow();
    pressAdd("Intensity");
    expect(text(inDialog("Front dim"))).toContain("50%");
    expect(text(inDialog("All stage"))).toContain("80%");
  });

  // @req US-894, FR-1596
  it("does not let a source or a master of the channel be chosen", () => {
    flow(show([master("All stage")]), [inputRow("All stage", 80)]);
    pressAdd("Intensity");
    expect(inDialog("Fill").disabled).toBe(true);
    expect(text(inDialog("Fill"))).toMatch(/source/i);
    expect(inDialog("All stage").disabled).toBe(true);
    expect(text(inDialog("All stage"))).toMatch(/master|connected/i);
    expect(inDialog("Front dim").disabled).toBe(false);
  });

  // @req US-894, FR-1596
  it("lists each master with its value and ×, and keeps + Add", () => {
    flow(show([master("Front dim")]), [inputRow("Front dim", 50)]);
    const intensity = section("Intensity");
    expect(text(intensity)).toContain("Front dim");
    expect(text(intensity)).toContain("50%");
    expect(button("Remove master Front dim", intensity)).toBeTruthy();
    expect(addButtons(intensity)).toHaveLength(1);
    const removers = all("button", intensity)
      .map((b) => b.getAttribute("aria-label") ?? "")
      .filter((l) => l.startsWith("Remove master"));
    expect(removers).toEqual(["Remove master Front dim"]);
  });

  // @req US-894, FR-1600
  it("removes a group master from one of its fixtures", () => {
    const send = flow(show([master("Front dim")]), [inputRow("Front dim", 50)]);
    click("Remove master Front dim", section("Intensity"));
    expect(sentMasters(send)).toEqual([{ type: "RemoveMaster", master: master("Front dim") }]);
  });

  // @req US-895, FR-1596
  it("marks a master below 100 % in the colour of a lowered master", () => {
    const chips = (rows: object[]) => flowMasters(channelWith("Intensity", rows));
    const [lowered] = chips([{ kind: "GrandMaster", percent: 50 }]);
    const [full] = chips([{ kind: "GrandMaster", percent: 100 }]);

    const [low] = chips([inputRow("Front dim", 50)]);
    const [open] = chips([inputRow("All stage", 100)]);

    expect([low?.bg, low?.fg]).toEqual([lowered?.bg, lowered?.fg]);
    expect([open?.bg, open?.fg]).toEqual([full?.bg, full?.fg]);
  });

  // @req US-895, FR-1596
  it("shows the masters on a phone", () => {
    flow(show([master("Front dim")]), [inputRow("Front dim", 50)], true);
    const card = must(document.querySelector('[aria-label="PAR 1 · Intensity"]'));
    expect(text(card)).toContain("Front dim");
    expect(text(card)).toContain("50%");
    expect(addButtons(card)).toHaveLength(0);
  });
});

interface Choice {
  label: string;
  input: object;
  level: number;
  disabled?: string;
}
type Choices = (show: State, fixture: number, attribute: Attribute) => Choice[];

/** The library of masters, loaded late so that each test fails on its own. */
async function masterChoices(): Promise<Choices> {
  const path = "../src/lib/masters";
  const library = (await import(/* @vite-ignore */ path)) as { masterChoices: Choices };
  return library.masterChoices;
}

const choiceFor = (choices: Choice[], input: object) =>
  must(choices.find((c) => JSON.stringify(c.input) === JSON.stringify(input)));

describe("the choices of a master", () => {
  // @req US-894, FR-1596, FR-1602
  it("offers faders with their position and released group faders at 100 %", async () => {
    const choices = (await masterChoices())(show(), 1, "Intensity");
    expect(choiceFor(choices, control("Front dim")).level).toBe(50);
    expect(choiceFor(choices, control("Front dim")).disabled).toBeUndefined();
    const red = (await masterChoices())(show(), 1, "Red");
    const groupFader = { from: "GroupChannel", group: "Front PARs", channel: "Intensity" };
    expect(choiceFor(red, groupFader).level).toBe(100);
  });

  // @req US-894, FR-1596
  it("says why a source of the channel or its master cannot be chosen", async () => {
    const list = await masterChoices();
    const state = show([master("All stage")]);
    const choices = list(state, 1, "Intensity");
    expect(choiceFor(choices, control("Fill")).disabled).toMatch(/source/i);
    expect(choiceFor(choices, control("All stage")).disabled).toMatch(/master|connected/i);
    expect(choiceFor(list(state, 1, "Red"), control("Fill")).disabled).toBeUndefined();
  });
});

describe("masters in the Link panel", () => {
  // @req US-895, FR-1601
  it("lists each connection as a × master row that can be removed", () => {
    const layout = deskLayout();
    const sent: unknown[] = [];
    const props = liveProps({
      layout,
      page: 0,
      index: 0,
      show: show([master("Front dim")], { layouts: [layout] }),
      selection: [],
      send: (m: unknown) => sent.push(m),
      onedit: () => undefined,
      oncopy: () => undefined,
      onclose: () => undefined,
    });
    mounted = mount(ControlProperties as unknown as Component<typeof props>, {
      target: document.body,
      props,
    });
    flushSync();
    const rows = all("*", document.body).filter(
      (e) =>
        text(e).includes("× master · Front PARs · Intensity") && e.querySelector("button") !== null,
    );
    const row = rows.at(-1);
    expect(row, "the row of the master").toBeTruthy();
    const remove = all("button", row).find((b) =>
      /remove/i.test(b.getAttribute("aria-label") ?? text(b)),
    );

    press(must(remove) as HTMLElement);

    expect(sent).toContainEqual({ type: "RemoveMaster", master: master("Front dim") });
  });
});

describe("masters in By control and Connections", () => {
  // @req US-895, FR-1601
  it("shows a master on the card of its control in By control", () => {
    const state = {
      ...desk(),
      masters: [master("Fader 1", { type: "Group", group: "Front wash" })],
    } as unknown as State;
    const props = liveProps({
      show: state,
      send: () => undefined,
      connected: true,
      report: { query: { Fixtures: { fixtures: [1, 2, 3] } }, fixtures: flows() },
      onopenfixture: () => undefined,
    });
    mounted = mount(SignalFlowByControl, { target: document.body, props });
    flushSync();

    const card = must(document.querySelector('article[aria-label="Fader 1"]'));

    expect(text(card)).toContain("× master · Front wash · Intensity");
  });

  // @req US-895, FR-1601
  it("shows a master as a master in Connections", () => {
    const props = liveProps<{ ctx: ScreenContext }>({
      ctx: {
        show: show([master("Front dim")]),
        send: () => undefined,
        layout: "wide",
        width: 1440,
        height: 900,
        panels: "side",
        selection: [],
        select: () => {},
        open: () => {},
        library: { found: undefined, manufacturers: [], opened: undefined },
        flow: undefined,
        connected: true,
        section: "Connections",
      } as unknown as ScreenContext,
    });
    mounted = mount(SignalFlowScreen, { target: document.body, props });
    flushSync();

    const table = must(
      document.querySelector('table[aria-label="Connection matrix of controls and fixtures"]'),
    );
    const row = all("tbody tr", table).find((r) => text(r).includes("Front dim"));

    expect(row, "the row of the fader").toBeTruthy();
    expect((row as Element).outerHTML).toMatch(/master/i);
  });
});
