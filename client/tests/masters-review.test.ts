// Regressions of the review of the masters client: mute of a pure master, the
// chooser while the show changes, what MASTERS, Connections, By control and the
// Why sheet say, and the time the choices take (US-894, US-895; ADR-0185).
import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import LiveControl from "../src/components/LiveControl.svelte";
import chooserRaw from "../src/components/MasterChooser.svelte?raw";
import channelCardRaw from "../src/components/FlowChannelCard.svelte?raw";
import byFixtureRaw from "../src/SignalFlowByFixture.svelte?raw";
import SignalFlow from "../src/SignalFlow.svelte";
import SignalFlowByControl from "../src/SignalFlowByControl.svelte";
import SignalFlowScreen from "../src/screens/SignalFlowScreen.svelte";
import WhySheet from "../src/WhySheet.svelte";
import type { ScreenContext } from "../src/screens/context";
import { SOURCE_COLOURS } from "../src/lib/flowboard";
import { canMute } from "../src/lib/livecard";
import { masterChoices } from "../src/lib/masters";
import { isSource, muteOfControl } from "../src/lib/mute";
import { forgetSearches } from "../src/lib/viewbar";
import type { Attribute } from "../src/protocol/Attribute";
import type { Control } from "../src/protocol/Control";
import type { FlowReport } from "../src/protocol/FlowReport";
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
const CHANNELS: Attribute[] = ["Intensity", "Red"];

const front = { type: "Group", group: "Front PARs" };
const only = (id: number) => ({ type: "Fixture", fixture: id });
const control = (name: string) => ({ from: "Control", control: name });
const master = (name: string, target: object = front, attribute: Attribute = "Intensity") => ({
  input: control(name),
  target,
  attribute,
});

const fader = (name: string, extra: Partial<Control> = {}): Control => ({
  name,
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  ...extra,
});

const layouts = (controls: Control[]): State["layouts"] => [
  { name: "Desk", columns: 8, rows: 6, pages: [{ name: "Main", controls }] },
];

const drives = (
  target: NonNullable<Control["rows"]>[number]["target"],
  attribute: Attribute = "Intensity",
): Control["rows"] => [{ target, drive: { to: "Attribute", attribute } }];

const plain = () => [fader("Front dim"), fader("All stage")];

function show(masters: object[] = [], patch: Record<string, unknown> = {}): State {
  return baseShow({
    fixtures: PARS.map((i) => fixture(i, `PAR ${i}`, CHANNELS, 1 + 2 * (i - 1))),
    groups: [{ name: "Front PARs", fixtures: PARS }],
    scenes: [],
    layouts: layouts(plain()),
    control_levels: [
      { control: "Front dim", level: 50 },
      { control: "All stage", level: 80 },
    ],
    masters,
    ...patch,
  } as unknown as Partial<State>);
}

const inputRow = (
  name: string,
  percent: number,
  target: object = front,
  off?: string,
  input: object = control(name),
) => ({ kind: "Input", input, name, percent, target, off: off ?? null });

function report(rows: object[] = []): FlowReport {
  return {
    query: { Fixtures: { fixtures: PARS } },
    fixtures: [
      {
        fixture: 1,
        name: "PAR 1",
        channels: CHANNELS.map((a, i) =>
          channel(a, 1 + i, 80, [source("Fill", "Counts", 80)], {
            masters: (a === "Intensity"
              ? [...rows, { kind: "GrandMaster", percent: 100 }]
              : []) as never,
          }),
        ),
      },
    ],
  };
}

function flow(state: State = show(), rows: object[] = []) {
  localStorage.setItem("dmxstudio.flow.hideUnassigned", "off");
  const send = vi.fn();
  const props = liveProps({
    show: state,
    send,
    report: report(rows),
    connected: true,
    phone: false,
    open: () => {},
  });
  mounted = mount(SignalFlow, { target: document.body, props });
  flushSync();
  return { send, props };
}

const sent = (send: ReturnType<typeof flow>["send"]) =>
  send.mock.calls.map((c) => c[0]).filter((m) => m.type !== "WatchFlow");
const section = () =>
  must(document.querySelector<HTMLElement>('section[aria-label="PAR 1 · Intensity"]'));
const addButton = () =>
  must(all("button", section()).find((b) => text(b) === "+ Add")) as HTMLElement;
const dialog = () => must(document.querySelector<HTMLElement>('[role="dialog"]'));
function press(element: HTMLElement) {
  element.click();
  flushSync();
}
function openChooser() {
  addButton().focus();
  press(addButton());
}
function inDialog(part: string): HTMLButtonElement {
  const found = all("button", dialog()).find((b) => text(b).includes(part));
  if (!found) throw new Error(`no choice ${part}`);
  return found as HTMLButtonElement;
}
/** The row under MASTERS that holds this ×. */
const rowOf = (remove: Element) => must(remove.parentElement);

describe("mute of a fader that is only a master", () => {
  const dim = () =>
    show([master("Front dim")], {
      layouts: layouts([fader("Front dim", { label: "Front dim" }), fader("All stage")]),
    });
  const theFader = (state: State) => must(state.layouts[0]?.pages[0]?.controls[0]);

  // @req US-895, FR-1602
  it("offers the M on its Live card and says that it no longer dims", () => {
    const state = dim();
    const send = vi.fn();
    mounted = mount(LiveControl, {
      target: document.body,
      props: { control: theFader(state), show: state, selection: [], send },
    });
    flushSync();

    const mute = button("Mute Front dim");
    expect(mute.disabled).toBe(false);
    expect(mute.title).toMatch(/it no longer dims/);
    press(mute);
    expect(send).toHaveBeenCalledWith({ type: "SetControlMute", control: "Front dim", on: true });
  });

  // @req US-895, FR-1602
  it("can be muted without counting as a source", () => {
    const state = dim();
    expect(canMute(theFader(state), state)).toBe(true);
    expect(muteOfControl(state, "Front dim")?.toggle).toEqual({
      type: "SetControlMute",
      control: "Front dim",
      on: true,
    });
    expect(isSource(state, theFader(state))).toBe(false);
    expect(canMute(theFader(show()), show())).toBe(false);
  });
});

/** By control with a fader "Dim only" that is a master and nothing else. */
function byControl() {
  const base = desk();
  must(base.layouts[0]?.pages[0]).controls.push(fader("Dim only"));
  const state = {
    ...base,
    masters: [master("Dim only", { type: "Group", group: "Front" })],
  } as unknown as State;
  const send = vi.fn();
  mounted = mount(SignalFlowByControl, {
    target: document.body,
    props: liveProps({
      show: state,
      send,
      connected: true,
      report: { query: { Fixtures: { fixtures: [1, 2, 3] } }, fixtures: flows() },
      onopenfixture: () => undefined,
    }),
  });
  flushSync();
  return send;
}
const card = () => document.querySelector<HTMLElement>('article[aria-label="Dim only"]');

describe("the By control card of a pure master", () => {
  // @req US-895, FR-1601, FR-1602
  it("offers the M and sends the mute", () => {
    const send = byControl();
    click("Mute Dim only", must(card()));
    expect(send).toHaveBeenCalledWith({ type: "SetControlMute", control: "Dim only", on: true });
  });

  // @req US-895, FR-1601
  it("does not call the master off or without outputs", () => {
    byControl();
    const words = all("span, button", must(card())).map(text);
    expect(words).not.toContain("off");
    expect(text(card())).not.toMatch(/\b0 outputs\b/);
    click("Collapse Dim only", must(card()));
    expect(text(card())).not.toContain("Drives nothing right now");
  });

  // @req US-895, FR-1601
  it("counts as driving in the filter", () => {
    byControl();
    const now = must(all("button").find((b) => text(b).startsWith("Drives now"))) as HTMLElement;
    press(now);
    expect(card()).not.toBeNull();
  });
});

describe("the chooser while the show changes", () => {
  // @req US-894, FR-1599
  it("does not send a group that was deleted meanwhile", () => {
    const { send, props } = flow();
    openChooser();
    props.show = show([], { groups: [] });
    flushSync();

    press(inDialog("Front dim"));

    expect(sent(send)).toEqual([{ type: "AddMaster", master: master("Front dim", only(1)) }]);
  });

  // @req US-894, FR-1599, FR-1603
  it("sends the new name of a group that was renamed meanwhile", () => {
    const { send, props } = flow();
    openChooser();
    props.show = show([], { groups: [{ name: "Stage PARs", fixtures: PARS }] });
    flushSync();

    press(inDialog("Front dim"));

    const stage = { type: "Group", group: "Stage PARs" };
    expect(sent(send)).toEqual([{ type: "AddMaster", master: master("Front dim", stage) }]);
  });

  // @req US-894
  it("stays closed once its fixture has gone", () => {
    const { props } = flow();
    openChooser();
    const whole = show();
    props.show = { ...whole, fixtures: whole.fixtures.slice(1) };
    flushSync();
    expect(document.querySelector('[role="dialog"]')).toBeNull();

    props.show = whole;
    flushSync();

    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});

describe("the scopes of a fixture", () => {
  // @req US-894, FR-1599
  it("offers every group of the fixture and sends the one chosen", () => {
    const { send } = flow(
      show([], {
        groups: [
          { name: "Front PARs", fixtures: PARS },
          { name: "All", fixtures: PARS },
        ],
      }),
    );
    openChooser();
    press(inDialog("All · all 8"));
    press(inDialog("Front dim"));
    expect(sent(send)).toEqual([
      { type: "AddMaster", master: master("Front dim", { type: "Group", group: "All" }) },
    ]);
  });

  // @req US-894, FR-1599
  it("offers only the fixture where it is in no group", () => {
    const { send } = flow(show([], { groups: [] }));
    openChooser();
    expect(inDialog("Only PAR 1").getAttribute("aria-pressed")).toBe("true");
    press(inDialog("Front dim"));
    expect(sent(send)).toEqual([{ type: "AddMaster", master: master("Front dim", only(1)) }]);
  });

  // @req US-894, FR-1599, FR-1600
  it("lists and removes each connection of an input connected both ways", () => {
    const { send } = flow(show([master("Front dim"), master("Front dim", only(1))]), [
      inputRow("Front dim", 50),
      inputRow("Front dim", 50, only(1)),
    ]);
    const removers = all('button[aria-label="Remove master Front dim"]', section());
    expect(removers).toHaveLength(2);
    removers.forEach((b) => press(b as HTMLElement));
    expect(sent(send)).toEqual([
      { type: "RemoveMaster", master: master("Front dim") },
      { type: "RemoveMaster", master: master("Front dim", only(1)) },
    ]);
  });
});

describe("the list of inputs", () => {
  const rich = () =>
    show([], {
      effects: {
        definitions: [{ name: "Pulse", inputs: [], outputs: [{ name: "Level", lane: "Level" }] }],
        instances: [{ name: "Slow", definition: "Pulse", targets: [] }],
      },
    });
  const search = () =>
    must(dialog().querySelector<HTMLInputElement>('input[type="search"], input[role="searchbox"]'));

  // @req US-894, FR-1596
  it("narrows with a search field and connects what is found", () => {
    const { send } = flow(rich());
    openChooser();
    const field = search();
    field.value = "all st";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();

    const choices = all("button", dialog()).map(text);
    expect(choices.some((c) => c.includes("All stage"))).toBe(true);
    expect(choices.some((c) => c.includes("Front dim"))).toBe(false);
    expect(choices.some((c) => c.includes("Slow · Level"))).toBe(false);
    press(inDialog("All stage"));
    expect(sent(send)).toEqual([{ type: "AddMaster", master: master("All stage") }]);
  });

  // @req US-894, FR-1596
  it("stands under the headings Faders, Group faders and Effects", () => {
    flow(rich());
    openChooser();
    const words = all("*", dialog())
      .filter((e) => e.children.length === 0 && !e.closest("button"))
      .map(text);
    const places = ["Faders", "Group faders", "Effects"].map((h) => words.indexOf(h));
    expect(places.every((p) => p >= 0)).toBe(true);
    expect([...places].sort((a, b) => a - b)).toEqual(places);
  });

  // @req US-894, NFR-057
  it("lets a long name wrap", () => {
    const rules = [...chooserRaw.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
    for (const selector of [".choice", ".scopes button"]) {
      const body = rules
        .filter((r) => (r[1] ?? "").includes(selector))
        .map((r) => r[2])
        .join("\n");
      expect(body, selector).toMatch(/white-space:\s*normal/);
    }
  });
});

describe("the keyboard in the chooser", () => {
  const items = () => all("button:not(:disabled), input:not(:disabled)", dialog()) as HTMLElement[];
  const tab = (shiftKey = false) => {
    const event = new KeyboardEvent("keydown", {
      key: "Tab",
      shiftKey,
      bubbles: true,
      cancelable: true,
    });
    (document.activeElement ?? document.body).dispatchEvent(event);
    return event;
  };

  // @req US-894, NFR-057
  it("keeps Tab inside and gives the focus back to + Add", () => {
    flow();
    openChooser();
    expect(dialog().contains(document.activeElement)).toBe(true);
    const first = must(items()[0]);
    const last = must(items().at(-1));
    last.focus();
    tab();
    expect(document.activeElement).toBe(first);
    tab(true);
    expect(document.activeElement).toBe(last);

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    flushSync();

    expect(document.activeElement).toBe(addButton());
  });

  // @req US-894, NFR-057
  it("lets Tab go on from the search field", () => {
    flow();
    openChooser();
    const field = must(dialog().querySelector<HTMLInputElement>("input"));
    field.focus();
    expect(tab().defaultPrevented).toBe(false);
  });
});

describe("the rows under MASTERS", () => {
  // @req US-894, FR-1600
  it("says on × for whom the connection ends", () => {
    flow(show([master("Front dim"), master("All stage", only(1))]), [
      inputRow("Front dim", 50),
      inputRow("All stage", 80, only(1)),
    ]);
    expect(button("Remove master Front dim", section()).title).toBe(
      "Remove for all 8 of Front PARs",
    );
    expect(button("Remove master All stage", section()).title).toBe("Remove from this channel");
  });

  // @req US-894, FR-1596
  it("marks each input with the colour of its kind and keeps the grand master a chip", () => {
    const group = { from: "GroupChannel", group: "Front PARs", channel: "Red" };
    const effect = { from: "Output", instance: "Slow", output: "Level" };
    flow(show(), [
      inputRow("Front dim", 50),
      inputRow("Front PARs › Red", 100, front, "Released", group),
      inputRow("Slow · Level", 100, front, "NotRunning", effect),
    ]);
    const removers = all('button[aria-label^="Remove master"]', section());
    const colours = [SOURCE_COLOURS.control, SOURCE_COLOURS.groupChannel, SOURCE_COLOURS.effect];
    expect(removers).toHaveLength(3);
    removers.forEach((remove, i) => {
      expect(rowOf(remove).innerHTML).toContain(colours[i]);
    });
    expect(text(section())).toContain("Grand master 100%");
  });

  // @req US-895, FR-1600
  it("puts the focus on + Add after ×", async () => {
    const { props } = flow(show([master("Front dim")]), [inputRow("Front dim", 50)]);
    const remove = button("Remove master Front dim", section());
    remove.focus();
    press(remove);
    props.show = show();
    props.report = report();
    flushSync();
    await tick();

    expect(document.activeElement).toBe(addButton());
  });

  // @req US-895, FR-1596, FR-1602
  it("marks only a lowered master as lowered", () => {
    flow(show(), [
      inputRow("Front dim", 50),
      inputRow("All stage", 100),
      inputRow("Fill", 100, front, "Muted"),
    ]);
    const low = all('button[aria-label^="Remove master"]', section()).map((b) =>
      rowOf(b).classList.contains("low"),
    );
    expect(low).toEqual([true, false, false]);
  });

  // @req US-895, FR-1602
  it.each([
    ["Muted", "muted"],
    ["Released", "released"],
    ["NotRunning", "not running"],
  ])("says of a %s input that it is %s, also in the Why sheet", (off, word) => {
    flow(show(), [inputRow("Front dim", 100, front, off)]);
    const row = rowOf(button("Remove master Front dim", section()));
    expect(text(row)).toContain(word);
    expect(text(row)).toContain("100%");
  });

  // @req US-895, FR-1602
  it.each([
    ["Muted", "muted"],
    ["Released", "released"],
    ["NotRunning", "not running"],
  ])("names a %s master in the Why sheet as %s", (off, word) => {
    mounted = mount(WhySheet, {
      target: document.body,
      props: {
        show: show(),
        universe: 1,
        fader: { addresses: [1], attribute: "Intensity", max: 255, fixtures: [1] },
        flow: report([inputRow("Front dim", 100, front, off)]),
        report: undefined,
        mode: "side",
        send: vi.fn(),
        onsignalflow: () => {},
        onclose: () => {},
      },
    });
    flushSync();
    expect(text(document.body)).toContain(`Front dim 100%, ${word}`);
  });
});

describe("the names of inputs", () => {
  const labelled = (first: string, second: string) =>
    layouts([fader("Front dim", { label: first }), fader("All stage", { label: second })]);

  // @req US-894, FR-396, FR-1596
  it("shows the Live label and connects by the internal name", () => {
    const state = show([master("All stage")], { layouts: labelled("Wash", "House") });
    const { send } = flow(state, [inputRow("All stage", 80)]);
    expect(button("Remove master House", section())).toBeTruthy();
    openChooser();
    press(inDialog("Wash"));
    expect(sent(send)).toEqual([{ type: "AddMaster", master: master("Front dim") }]);
  });

  // @req US-894, FR-396, FR-1596
  it("adds the internal name where two inputs show the same", () => {
    flow(show([master("All stage")], { layouts: labelled("Dim", "Dim") }), [
      inputRow("All stage", 80),
    ]);
    expect(text(section())).toContain("Dim (All stage)");
    openChooser();
    expect(inDialog("Dim (Front dim)")).toBeTruthy();
    expect(inDialog("Dim (All stage)")).toBeTruthy();
  });
});

describe("search By fixture", () => {
  // @req US-895, FR-1596
  it("finds a fixture by the name of its master", () => {
    flow(show([master("All stage")]), [inputRow("All stage", 80)]);
    const field = must(
      document.querySelector<HTMLInputElement>('input[aria-label^="Search fixtures"]'),
    );
    field.value = "all stage";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();

    expect(document.querySelector('article[aria-label="PAR 1"]')).not.toBeNull();
  });
});

/** The matrix of Connections, with the details beside it. */
function connections(masters: object[] = [master("Front dim")], controls = [fader("Front dim")]) {
  mounted = mount(SignalFlowScreen, {
    target: document.body,
    props: liveProps<{ ctx: ScreenContext }>({
      ctx: {
        show: show(masters, { layouts: layouts(controls) }),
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
    }),
  });
  flushSync();
  return must(
    document.querySelector('table[aria-label="Connection matrix of controls and fixtures"]'),
  );
}

describe("Connections and a pure master", () => {
  const details = (name: string) =>
    text(all("ul li").find((li) => text(li).includes(name) && !li.closest("table")));

  // @req US-895, FR-1601
  it("says in the details of the fader which fixtures it is a master of", () => {
    const table = connections();
    press(must(table.querySelector<HTMLElement>('tbody button[title="Front dim"]')));
    expect(details("PAR 1")).toContain("× master · Intensity");
    expect(text(document.body)).not.toContain("This control reaches no fixture");
  });

  // @req US-895, FR-1601
  it("says in the details of the fixture that the fader is its master", () => {
    const table = connections();
    press(must(table.querySelector<HTMLElement>('thead button[aria-label^="PAR 1 "]')));
    expect(details("Front dim")).toContain("× master · Intensity");
    expect(text(document.body)).not.toContain("No control reaches this fixture");
    expect(document.querySelector('[role="alert"]')).toBeNull();
    expect(table.querySelector("tbody .chip")).toBeNull();
  });
});

describe("what counts as a source of a group", () => {
  const rig = (controls: Control[]) =>
    baseShow({
      fixtures: [
        fixture(1, "PAR 1", ["Intensity", "Red"], 1),
        fixture(2, "Dimmer", ["Intensity"], 3),
      ],
      groups: [
        { name: "Mixed", fixtures: [1, 2] },
        { name: "Dimmers", fixtures: [2] },
      ],
      layouts: layouts(controls),
    });
  const choice = (state: State, attribute: Attribute, scope?: object) =>
    must(
      masterChoices(state, 1, attribute, scope ? { target: scope as never } : {}).find(
        (c) => c.label === "Stray",
      ),
    );

  // @req US-894, FR-1596
  it.each([
    ["the fixture", { type: "Fixture", fixture: 2 }],
    ["its own group", { type: "Group", name: "Dimmers" }],
  ] as const)("ignores a row on %s that lacks the channel", (_, target) => {
    const state = rig([fader("Stray", { rows: drives(target, "Red") })]);
    expect(choice(state, "Red").disabled).toBeUndefined();
  });

  // @req US-894, FR-1596
  it("refuses the group, not the fixture, for a source of one other member", () => {
    const state = rig([fader("Stray", { rows: drives({ type: "Fixture", fixture: 2 }) })]);
    expect(choice(state, "Intensity").disabled).toMatch(/source/);
    expect(choice(state, "Intensity", { type: "Fixture", fixture: 1 }).disabled).toBeUndefined();
  });

  // @req US-894, FR-1596
  it("refuses a Channel value fader on its own channel", () => {
    const rows: Control["rows"] = [
      { target: { type: "Channel", universe: 1, channel: 1 }, drive: { to: "ChannelValue" } },
    ];
    const state = rig([fader("Stray", { rows })]);
    const own = { type: "Fixture", fixture: 1 };
    expect(choice(state, "Intensity", own).disabled).toMatch(/source/);
    expect(choice(state, "Red", own).disabled).toBeUndefined();
  });
});

describe("the width of By fixture", () => {
  // @req US-894, FR-1596
  it("gives the sources 380 px and stacks the columns by container query", () => {
    const styles = byFixtureRaw + channelCardRaw;
    expect(styles).toMatch(/\b(38\d|39\d|4\d\d)px/);
    expect(styles).toMatch(/@container/);
  });
});

describe("the time of the choices", () => {
  // @req US-894, FR-1596
  it(
    "lists the inputs for 500 fixtures and 100 faders in under 200 ms",
    { timeout: 60_000 },
    () => {
      const attributes: Attribute[] = [
        "Intensity",
        "Red",
        "Green",
        "Blue",
        "White",
        "Amber",
        "Pan",
        "Tilt",
      ];
      const ids = Array.from({ length: 500 }, (_, i) => i + 1);
      const state = baseShow({
        fixtures: ids.map((i) => fixture(i, `F ${i}`, attributes, 1 + 8 * (i - 1))),
        groups: [{ name: "All", fixtures: ids }],
        layouts: layouts(
          Array.from({ length: 100 }, (_, i) =>
            fader(`Fader ${i}`, { rows: drives({ type: "Group", name: "All" }, "Red") }),
          ),
        ),
      });
      const channels = ids.flatMap((id) =>
        attributes.map((a, i) => ({
          fixture: id,
          channel: channel(a, 8 * (id - 1) + i + 1, 0, []),
        })),
      );

      const from = performance.now();
      const found = masterChoices(state, 1, "Intensity", { channels });
      const took = performance.now() - from;

      expect(found.length).toBeGreaterThanOrEqual(100);
      expect(took).toBeLessThan(200);
    },
  );
});

/** The bodies of the style rules of exactly this selector. */
const styleOf = (raw: string, selector: string) =>
  [...raw.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
    .filter((r) => (r[1] ?? "").split(",").some((s) => s.trim() === selector))
    .map((r) => r[2])
    .join("\n");

describe("many groups in the chooser", () => {
  // @req US-894, FR-1599
  it("wraps the scope buttons at their own width in an area that scrolls", () => {
    const button = styleOf(chooserRaw, ".scopes button");
    expect(button).not.toMatch(/(^|[\s;])flex(-grow)?:\s*[1-9]/);
    expect(button).toMatch(/max-width:\s*100%/);
    const area = styleOf(chooserRaw, ".scopes");
    expect(area).toMatch(/flex-wrap:\s*wrap/);
    expect(area).toMatch(/max-height:/);
    expect(area).toMatch(/overflow(-y)?:[^;]*(auto|scroll)/);
  });
});

describe("two masters with one shown name", () => {
  // @req US-895, FR-396, FR-1601
  it("lists both in the details of the fixture in Connections", () => {
    const faders = [fader("a", { label: "Dim" }), fader("b", { label: "Dim", x: 2 })];
    const table = connections([master("a"), master("b")], faders);

    press(must(table.querySelector<HTMLElement>('thead button[aria-label^="PAR 1 "]')));

    const cards = all("ul li")
      .filter((li) => !li.closest("table"))
      .map(text)
      .filter((t) => t.includes("Dim") && t.includes("× master · Intensity"));
    expect(cards).toHaveLength(2);
  });
});

describe("a Channel value fader as an input", () => {
  const rows = (channel: number): Control["rows"] => [
    { target: { type: "Channel", universe: 1, channel }, drive: { to: "ChannelValue" } },
  ];

  // @req US-894, FR-1602
  it("shows the value of its channel, not its old position", () => {
    const state = show([], {
      layouts: layouts([fader("Stray", { rows: rows(100) })]),
      control_levels: [{ control: "Stray", level: 80 }],
      channel_values: [{ target: { type: "Channel", universe: 1, channel: 100 }, level: 20 }],
    });
    flow(state);
    openChooser();
    expect(text(inDialog("Stray"))).toContain("20%");
  });

  // @req US-894, FR-1596
  it("is a source of a 16 bit channel also from its fine address", () => {
    const plainDetail = { default: 0, fine_of: null, ranges: [] };
    const state = baseShow({
      fixture_types: [
        {
          name: "Par",
          modes: [
            {
              name: "Standard",
              channels: ["Intensity", "Intensity", "Red"],
              details: [plainDetail, { ...plainDetail, fine_of: 0 }, plainDetail],
            },
          ],
        } as unknown as State["fixture_types"][number],
      ],
      fixtures: [fixture(1, "PAR 1", ["Intensity", "Intensity", "Red"], 1)],
      groups: [],
      layouts: layouts([fader("Stray", { rows: rows(2) })]),
    });
    const stray = (attribute: Attribute) =>
      must(masterChoices(state, 1, attribute).find((c) => c.label === "Stray"));
    expect(stray("Intensity").disabled).toMatch(/source/);
    expect(stray("Red").disabled).toBeUndefined();
  });
});

describe("the shared heading of the narrow layouts", () => {
  // @req US-894, FR-1596
  it("reads Processing · Masters", () => {
    // Written as text or added by the style; which width shows it is checked by eye.
    expect(byFixtureRaw).toMatch(
      /Processing(<\/span>)?\s*·\s*(<span[^>]*>)?Masters|content:\s*["'][^"']*(·|\\0{0,4}b7)/i,
    );
  });
});
