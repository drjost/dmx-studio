// The virtual Intensity of fixtures without an Intensity channel (US-897,
// ADR-0186): how Channels, Signal flow and "Why this value?" show it, wide and
// on a phone, and which choices of the client count it as Intensity.
//
// `fixture.channels` of the state stays as patched. In the flow report the
// virtual Intensity is an Intensity channel without addresses whose
// `virtual_output` is its level after the masters; each colour it scales has
// a master of the kind "Intensity". The Channels report gives its levels in
// `virtual_intensity`. These fields are new, so the reports are cast.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import LiveControl from "../src/components/LiveControl.svelte";
import FixtureProperties from "../src/FixtureProperties.svelte";
import WhySheet from "../src/WhySheet.svelte";
import PhoneChannels from "../src/phone/PhoneChannels.svelte";
import ChannelsScreen from "../src/screens/ChannelsScreen.svelte";
import SignalFlow from "../src/SignalFlow.svelte";
import SignalFlowByControl from "../src/SignalFlowByControl.svelte";
import { controlCards } from "../src/lib/bycontrol";
import { bands, bandTitle } from "../src/lib/channelsview";
import { gridPressMessages } from "../src/lib/colourgrid";
import { attributeChoices, derivedLevel, leftAlone } from "../src/lib/controls";
import { channelItems } from "../src/lib/effectscreen";
import { currentLevel, linkRows, reaches } from "../src/lib/linking";
import { leftAloneText } from "../src/lib/linkpanel";
import { masterChoices, masterFixtures } from "../src/lib/masters";
import { instanceChannels } from "../src/lib/mixing";
import { holds, partCount, storedText } from "../src/lib/scenes";
import { attributesOf, levelOf } from "../src/lib/show";
import { buildTree } from "../src/lib/targetpicker";
import { forgetSearches } from "../src/lib/viewbar";
import type { Attribute } from "../src/protocol/Attribute";
import type { ChannelsReport } from "../src/protocol/ChannelsReport";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { EffectInstance } from "../src/protocol/EffectInstance";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { FlowReport } from "../src/protocol/FlowReport";
import type { LinkRow } from "../src/protocol/LinkRow";
import type { Scene } from "../src/protocol/Scene";
import type { State } from "../src/protocol/State";
import { all, must, text } from "./fixtures/dom";
import { channel, source } from "./fixtures/flow";
import { at, fixture, show } from "./fixtures/show";

const PAR = 1;
const BATTEN = 9;
const WHEELS = 10;

const mounted: Record<string, unknown>[] = [];
beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("dmxstudio.flow.hideUnassigned", "off");
  forgetSearches();
});
afterEach(async () => {
  for (const m of mounted.splice(0)) await unmount(m);
  document.body.innerHTML = "";
  localStorage.clear();
  forgetSearches();
});

const front = { type: "Group", name: "Front" } as const;
const intensity = { to: "Attribute", attribute: "Intensity" } as const;

/** A fader with one row to the Intensity of the group "Front". */
const dim: Control = {
  name: "Dim",
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  rows: [{ target: front, drive: intensity, send: 100 }],
};

/** "Par" with an Intensity channel, "Batten" without one but with colours, "Wheels" without both. */
function rig(patch: Partial<State> = {}): State {
  return show({
    fixtures: [
      fixture(PAR, "Par", ["Intensity", "Red"], 1),
      { ...fixture(BATTEN, "Batten", ["Pan", "Red", "Amber"], 40), type_name: "Batten" },
      { ...fixture(WHEELS, "Wheels", ["Cyan", "Magenta", "Yellow"], 60), type_name: "Wheels" },
    ],
    universes: [{ universe: 1, route: null, values: [], set_channels: [] }],
    groups: [{ name: "Front", fixtures: [PAR, BATTEN, WHEELS] }],
    scenes: [],
    layouts: [
      { name: "Desk", columns: 8, rows: 6, pages: [{ name: "Main", controls: [dim] }] },
    ] as State["layouts"],
    ...patch,
  });
}

const factor = { kind: "Intensity", percent: 40 };
const grandMaster = { kind: "GrandMaster", percent: 50 } as const;

/** Everything from the fader "Dim" at 80% with the grand master at 50%. */
function report(): FlowReport {
  const sent = () => [source("Dim", "Counts", 80)];
  const real = channel("Intensity", 1, 80, sent(), { masters: [grandMaster], dmx: [102] });
  const virtual = {
    ...channel("Intensity", 0, 80, sent(), { masters: [grandMaster], addresses: [], dmx: [] }),
    virtual_output: 40,
  };
  const scaled = (attribute: Attribute, address: number) =>
    ({
      ...channel(attribute, address, 100, [source("Colour", "Counts", 100)]),
      dmx: [102],
      masters: [factor],
    }) as unknown as FlowChannel;
  return {
    query: { Fixtures: { fixtures: [PAR, BATTEN, WHEELS] } },
    fixtures: [
      { fixture: PAR, name: "Par", channels: [real, channel("Red", 2, 100, [])] },
      {
        fixture: BATTEN,
        name: "Batten",
        channels: [virtual, channel("Pan", 40, 0, []), scaled("Red", 41), scaled("Amber", 42)],
      },
      { fixture: WHEELS, name: "Wheels", channels: [channel("Cyan", 60, 0, [])] },
    ],
  };
}

/** The values of universe 1 for the same moment. */
function channels(): ChannelsReport {
  const before = new Array<number>(512).fill(0);
  const output = new Array<number>(512).fill(0);
  before[0] = 204;
  output[0] = 102;
  for (const address of [41, 42]) {
    before[address - 1] = 255;
    output[address - 1] = 102;
  }
  return {
    universe: 1,
    before,
    output,
    sources: [{ address: 1, kind: "Control", name: "Dim", group: null }],
    virtual_intensity: [
      {
        fixture: BATTEN,
        before: 80,
        output: 40,
        source: { kind: "Control", name: "Dim", group: null },
      },
    ],
  } as unknown as ChannelsReport;
}

/** The two forms of the Channels view; `rows` are the faders of a fixture, in order. */
const VIEWS = [
  {
    form: "wide",
    component: ChannelsScreen,
    rows: (name: string) =>
      all(".chan", must(document.querySelector(`section[aria-label="${name}"]`))),
    why: ".src",
  },
  {
    form: "phone",
    component: PhoneChannels,
    rows: (name: string) => {
      const found: Element[] = [];
      const head = all(".head").find((h) => text(h.querySelector("strong")) === name);
      let next = must(head).nextElementSibling;
      while (next?.classList.contains("row")) {
        found.push(next);
        next = next.nextElementSibling;
      }
      return found;
    },
    why: ".whybtn",
  },
] as const;
type View = (typeof VIEWS)[number];

function openChannels(view: View, state = rig()) {
  const sent: ClientMessage[] = [];
  mounted.push(
    mount(view.component as unknown as Component<{ ctx: unknown }>, {
      target: document.body,
      props: {
        ctx: {
          show: state,
          send: (m: ClientMessage) => sent.push(m),
          layout: view.form,
          width: 1440,
          height: 900,
          panels: "side",
          selection: [],
          select: () => {},
          open: () => {},
          flow: report(),
          channels: channels(),
          connected: true,
        },
      },
    }),
  );
  flushSync();
  return sent;
}

/** What an element says, on screen, as a title or as a label. */
const says = (within: Element) =>
  [within, ...all("*", within)]
    .flatMap((e) => [e.getAttribute("title"), e.getAttribute("aria-label")])
    .concat(text(within))
    .join(" | ");

const slider = (row: Element) => must(row.querySelector<HTMLInputElement>('input[type="range"]'));
/** The commands, without the reports that the view asks for. */
const commands = (sent: ClientMessage[]) => sent.filter((m) => !m.type.startsWith("Watch"));

describe.each(VIEWS)("Channels, $form", (view) => {
  // @req US-897, FR-1608
  it('shows the virtual Intensity first, "virtual" in place of an address', () => {
    openChannels(view);
    const rows = view.rows("Batten");
    expect(rows).toHaveLength(4);
    expect(text(rows[0])).toContain("Intensity");
    expect(text(at(rows, 0).querySelector(".addr"))).toBe("virtual");
    expect(rows.slice(1).map((r) => text(r.querySelector(".addr")))).toEqual(["40", "41", "42"]);
  });

  // @req US-897, FR-1608, FR-330
  it("shows its value before the masters", () => {
    openChannels(view);
    expect(text(view.rows("Batten")[0])).toContain("80%");
  });

  // @req US-897, FR-1608
  it("names it as a factor on the colours and on nothing else", () => {
    openChannels(view);
    const [, pan, red, amber] = view.rows("Batten").map(says);
    expect(red).toContain("Intensity 40%");
    expect(amber).toContain("Intensity 40%");
    expect(pan).not.toContain("Intensity");
    expect(says(at(view.rows("Par"), 1))).not.toContain("Intensity");
  });

  // @req US-897, FR-1605, FR-1608
  it("shows no virtual one for a real Intensity or a fixture without a light colour", () => {
    openChannels(view);
    const addresses = (name: string) => view.rows(name).map((r) => text(r.querySelector(".addr")));
    expect(addresses("Par")).toEqual(["1", "2"]);
    expect(text(view.rows("Par")[0])).toContain("Intensity");
    expect(addresses("Wheels")).toEqual(["60", "61", "62"]);
  });

  // @req US-897, FR-1605, FR-1608
  it("sets it by hand for the fixture, without a DMX channel", () => {
    const sent = openChannels(view);
    const input = slider(at(view.rows("Batten"), 0));
    input.value = input.max;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    expect(commands(sent)).toEqual([
      { type: "SetByHand", fixtures: [BATTEN], attribute: "Intensity", level: 100 },
    ]);
  });

  // @req US-897, FR-1605, FR-1608
  it("releases only its value set by hand", () => {
    const by_hand: State["by_hand"] = [
      { fixture: BATTEN, attribute: "Intensity" },
      { fixture: BATTEN, attribute: "Red" },
    ];
    const sent = openChannels(view, rig({ by_hand }));
    const release = all("button", at(view.rows("Batten"), 0)).find((b) =>
      b.getAttribute("aria-label")?.startsWith("Release"),
    );
    must(release as HTMLButtonElement | undefined).click();
    flushSync();
    expect(commands(sent)).toEqual([
      { type: "ReleaseByHand", fixtures: [BATTEN], attribute: "Intensity" },
    ]);
  });
});

describe("the block of a fixture with a virtual Intensity", () => {
  // @req US-897, FR-1605, FR-1608
  it("keeps its address range and leaves the other addresses free", () => {
    const list = bands(rig(), 1, false);
    const batten = must(
      list.find((b) => b.kind === "fixtures" && b.fixtures.some((f) => f.id === BATTEN)),
    );
    expect(bandTitle(batten)).toBe("Batten · Batten · 40–42");
    expect(batten.faders.map((f) => f.addresses)).toEqual([[], [40], [41], [42]]);
    const free = list.filter((b) => b.kind === "free").map((b) => [b.first, b.last]);
    expect(free).toEqual([
      [3, 39],
      [43, 59],
      [63, 512],
    ]);
  });
});

/** The text of the open sheet "Why this value?" for a fader of the Batten. */
function why(view: View, place: number): string {
  openChannels(view);
  const row = must(view.rows("Batten")[place]);
  must(row.querySelector<HTMLButtonElement>(view.why)).click();
  flushSync();
  const sheet = must(
    all('[role="dialog"]').find((e) => /Why/.test(text(e)) && /Masters|%/.test(text(e))),
  );
  return text(sheet);
}

describe.each(VIEWS)('"Why this value?", $form', (view) => {
  // @req US-897, FR-1608
  it('says "virtual" in place of an address, with the source and the value sent on', () => {
    const sheet = why(view, 0);
    expect(sheet).toMatch(/virtual/i);
    expect(sheet).not.toMatch(/U1|address [·\d]/);
    expect(sheet).toContain("Dim");
    expect(sheet).toMatch(/grand master 50%/i);
    expect(sheet).toContain("40%");
    expect(sheet).not.toContain("DMX");
  });

  // @req US-897, FR-1608
  it("names it as a factor of a colour", () => {
    const sheet = why(view, 2);
    expect(sheet).toContain("Intensity 40%");
    expect(sheet).toContain("41");
    expect(sheet).not.toContain("virtual");
  });
});

describe('"Why this value?" of a real Intensity', () => {
  // @req US-897, FR-1608
  it("looks as before", () => {
    mounted.push(
      mount(WhySheet, {
        target: document.body,
        props: {
          show: rig(),
          universe: 1,
          fader: { addresses: [1], attribute: "Intensity", max: 255, fixtures: [PAR] },
          flow: report(),
          report: channels(),
          mode: "side",
          send: () => {},
          onsignalflow: () => {},
          onclose: () => {},
        },
      }),
    );
    flushSync();
    expect(text(document.body)).toContain("U1 · 1");
    expect(text(document.body)).toContain("DMX 102");
    expect(text(document.body)).not.toContain("virtual");
  });
});

function openFlow(phone: boolean, state = rig()) {
  mounted.push(
    mount(SignalFlow, {
      target: document.body,
      props: {
        show: state,
        send: () => {},
        report: report(),
        connected: true,
        phone,
        open: () => {},
      },
    }),
  );
  flushSync();
}
const card = (fixtureName: string, name: string) =>
  must(document.querySelector(`section[aria-label="${fixtureName} · ${name}"]`));
const cards = (fixtureName: string) =>
  all(`section[aria-label^="${fixtureName} · "]`).map((c) => c.getAttribute("aria-label"));

describe.each([
  ["wide", false],
  ["phone", true],
] as const)("Signal flow, %s", (_, phone) => {
  // @req US-897, FR-1608
  it('shows the virtual Intensity first and marks it "virtual"', () => {
    openFlow(phone);
    expect(cards("Batten")).toEqual([
      "Batten · Intensity",
      "Batten · Pan",
      "Batten · Red",
      "Batten · Amber",
    ]);
    expect(text(card("Batten", "Intensity"))).toContain("virtual");
    expect(text(card("Batten", "Intensity"))).not.toContain("U1");
    expect(text(card("Batten", "Red"))).not.toContain("virtual");
  });

  // @req US-897, FR-1608, FR-1020
  it("shows it first too where the stored order of the type does not name it", () => {
    openFlow(phone, rig({ channel_orders: { Batten: ["Red", "Amber", "Pan"] } }));
    expect(cards("Batten")).toEqual([
      "Batten · Intensity",
      "Batten · Red",
      "Batten · Amber",
      "Batten · Pan",
    ]);
  });

  // @req US-897, FR-1608
  it("names it as a factor on the colours and on nothing else", () => {
    openFlow(phone);
    expect(text(card("Batten", "Red"))).toContain("Intensity 40%");
    expect(text(card("Batten", "Amber"))).toContain("Intensity 40%");
    expect(text(card("Batten", "Pan"))).not.toContain("Intensity");
    expect(text(card("Par", "Red"))).not.toContain("Intensity");
  });

  // @req US-897, FR-1608
  it("leaves a real Intensity without the mark", () => {
    openFlow(phone);
    expect(text(card("Par", "Intensity"))).not.toContain("virtual");
  });

  // @req US-897, FR-1607, FR-1229
  it("names the row of a control behind its source as on a real Intensity", () => {
    openFlow(phone);
    if (phone) {
      for (const name of ["Par", "Batten"]) {
        must(card(name, "Intensity").querySelector<HTMLButtonElement>("button")).click();
      }
      flushSync();
    }
    const row = (name: string) => text(card(name, "Intensity").querySelector("li.source"));
    expect(row("Par")).toContain("Front");
    expect(row("Batten")).toBe(row("Par"));
  });
});

describe("the output of the virtual Intensity in Signal flow", () => {
  // @req US-897, FR-1608
  it("is its level after the masters, without a DMX value", () => {
    openFlow(false);
    const out = must(card("Batten", "Intensity").querySelector(".out"));
    expect(text(out.querySelector(".value"))).toBe("40%");
    expect(text(out.querySelector(".dmxsub"))).toBe("");
    const real = must(card("Par", "Intensity").querySelector(".out"));
    expect(text(real.querySelector(".value"))).toBe("40%");
    expect(text(real.querySelector(".dmxsub"))).toBe("102");
  });

  // @req US-897, FR-1608
  it('is labelled "virtual" in By control', () => {
    const found = must(controlCards(rig(), report().fixtures).find((c) => c.name === "Dim"));
    expect(found.outputs.map((o) => [o.name, o.label, o.value])).toEqual([
      ["Par · Intensity", "Ch 1 · U1 · 1", "40%"],
      ["Batten · Intensity", "virtual", "40%"],
    ]);
  });
});

describe("the rows of Live controls", () => {
  // @req US-897, FR-1607, FR-1587
  it("count the fixture where they offer Intensity", () => {
    const offered = attributeChoices(dim, rig(), []);
    expect(offered.find((o) => o.attribute === "Intensity")?.text).toBe("2 of 3 fixtures");
  });

  // @req US-897, FR-1607, FR-1223
  it("leave only the fixture without Intensity and light colour alone", () => {
    expect(leftAlone(dim, rig(), [], "Intensity")).toEqual(["Wheels"]);
    expect(leftAloneText(rig(), dim, at(dim.rows, 0))).toBe(
      "Intensity: Wheels has none, left alone",
    );
  });

  // @req US-897, FR-1607, FR-1229
  it("reach the fixture, and take no channel of it", () => {
    const reached = reaches(dim, rig(), []);
    const batten = must(reached.find((r) => r.fixture.id === BATTEN));
    expect(batten.note).toBeUndefined();
    expect(batten.word).toBe("Dim");
    const wheels = must(reached.find((r) => r.fixture.id === WHEELS));
    expect(wheels.note).toBeDefined();
    const line = must(linkRows(dim, rig(), [], 40).find((r) => r.fixture === BATTEN));
    expect(line.note).toBeUndefined();
    const addresses = line.channels.map((c) => c.address);
    expect(addresses.filter((a) => a >= 40 && a <= 42)).toEqual([]);
  });

  // @req US-897, FR-1607
  it("read the level of the fixture", () => {
    const { rows: _, ...bare } = dim;
    void _;
    const fader: Control = {
      ...bare,
      behaviour: "Attribute",
      attribute: "Intensity",
      targets: [{ type: "Fixture", fixture: BATTEN }],
    };
    const batten = fixture(BATTEN, "Batten", ["Red"], 40, { Red: 100, Intensity: 40 });
    expect(derivedLevel(fader, rig({ fixtures: [batten] }), [])).toBe(40);
    expect(levelOf(rig({ fixtures: [batten] }), [BATTEN], "Intensity")).toBe(40);
  });

  // @req US-897, FR-1607, FR-1161
  it("let a cell of a colour grid with Intensity dim the fixture too", () => {
    const grid = { ...dim, kind: "ColourGrid", rows: [], grid_intensity: 60 } as Control;
    const colour = { red: 255, green: 0, blue: 0, white: 0, amber: 0, uv: 0 };
    const sent = gridPressMessages(grid, rig(), [PAR, BATTEN, WHEELS], colour as never);
    expect(sent).toContainEqual({
      type: "Set",
      fixtures: [PAR, BATTEN],
      attribute: "Intensity",
      level: 60,
      source: "Dim",
    });
  });
});

describe("the selected fixtures", () => {
  // @req US-897, FR-1607, FR-1608
  it("have Intensity first", () => {
    expect(attributesOf(rig(), [BATTEN])).toEqual(["Intensity", "Pan", "Red", "Amber"]);
    expect(attributesOf(rig(), [WHEELS])).toEqual(["Cyan", "Magenta", "Yellow"]);
  });
});

describe("the pickers", () => {
  // @req US-897, FR-1605
  it("offer no DMX channel for the virtual Intensity", () => {
    const nodes = buildTree(rig()).flatMap((s) => s.nodes);
    const found: string[] = [];
    const visit = (list: typeof nodes) =>
      list.forEach((n) => {
        if (n.link.type === "Channel") found.push(n.key);
        visit(n.children);
      });
    visit(nodes);
    const batten = new Set(found.filter((k) => /\.4\d$/.test(k)));
    expect([...batten]).toEqual(["channel:1.40", "channel:1.41", "channel:1.42"]);
  });
});

describe("effects", () => {
  const pulse: EffectInstance = {
    name: "Slow",
    definition: "Pulse",
    targets: [{ type: "Group", group: "Front" }],
  };
  const effects = (patch: Partial<State> = {}) =>
    rig({
      effects: {
        definitions: [
          { name: "Pulse", inputs: [], outputs: [{ name: "Intensity", lane: "Intensity" }] },
        ],
        instances: [pulse],
      },
      running_effects: ["Slow"],
      ...patch,
    });
  const driven = (state: State, instance = pulse) =>
    [PAR, BATTEN, WHEELS].map((id) =>
      instanceChannels(state, instance, must(state.fixtures.find((f) => f.id === id)), [
        "Intensity",
      ]),
    );

  // @req US-897, FR-1607
  it("drive it with an output of the name Intensity", () => {
    expect(driven(effects())).toEqual([["Intensity"], ["Intensity"], []]);
  });

  // @req US-897, FR-1607
  it("drive it with an output set to Intensity", () => {
    const set: EffectInstance = {
      ...pulse,
      channels: { Intensity: [{ channels: [{ to: "Attribute", attribute: "Intensity" }] }] },
    };
    expect(driven(effects(), set)).toEqual([["Intensity"], ["Intensity"], []]);
  });

  // @req US-897, FR-1607, FR-963
  it("offer it among the channels of an output", () => {
    const only = { ...pulse, targets: [{ type: "Fixture", fixture: BATTEN }] } as EffectInstance;
    const items = channelItems(effects(), only, "Intensity", undefined);
    expect(at(items, 0)).toMatchObject({ label: "Same name", note: "Intensity" });
    expect(items.map((i) => i.label)).toEqual([
      "Same name",
      "Intensity",
      "Pan",
      "Red",
      "Amber",
      "Nothing",
    ]);
    const group = channelItems(effects(), pulse, "Intensity", undefined);
    expect(group.find((i) => i.label === "Intensity")?.note).toBe("2 of 3");
  });

  // @req US-897, FR-1607, FR-1596
  it("count as a source of it in the chooser of masters", () => {
    const choices = masterChoices(effects(), BATTEN, "Intensity", {
      target: { type: "Fixture", fixture: BATTEN },
    });
    expect(choices.find((c) => c.label === "Slow · Intensity")?.disabled).toMatch(/source/);
  });
});

describe("masters", () => {
  // @req US-897, FR-1607, FR-1601
  it("of the Intensity of a group dim the fixture", () => {
    const state = rig({
      masters: [
        {
          input: { from: "Control", control: "Dim" },
          target: { type: "Group", group: "Front" },
          attribute: "Intensity",
        },
      ],
    });
    expect([...masterFixtures(state, "Dim")]).toEqual([
      [PAR, ["× master · Intensity"]],
      [BATTEN, ["× master · Intensity"]],
    ]);
  });

  // @req US-897, FR-1607, FR-1602
  it("offer the group fader Intensity of a group without an Intensity channel", () => {
    const labels = (id: number) =>
      masterChoices(rig({ groups: [{ name: "Row", fixtures: [id] }] }), id, "Red")
        .filter((c) => c.kind === "groupChannel")
        .map((c) => c.label);
    expect(labels(BATTEN)).toEqual(["Row › Intensity", "Row › Pan", "Row › Red", "Row › Amber"]);
    expect(labels(WHEELS)).not.toContain("Row › Intensity");
  });

  // @req US-897, FR-1607, FR-1596
  it("refuse what is a source of it already", () => {
    const choices = masterChoices(rig(), BATTEN, "Intensity", {
      target: { type: "Fixture", fixture: BATTEN },
    });
    for (const label of ["Dim", "Front › Intensity"]) {
      expect(choices.find((c) => c.label === label)?.disabled, label).toMatch(/source/);
    }
    expect(choices.find((c) => c.label === "Front › Red")?.disabled).toBeUndefined();
  });
});

// The server shows such a fader at the level of the first fixture of its
// target that has an Intensity: 100% for a virtual one.
describe("a fader that was never moved", () => {
  const { rows: _, ...bare } = dim;
  void _;
  /** The fader with a row, and in the short form with a target. */
  const forms: [string, Control][] = [
    ["a row", dim],
    ["a group as its target", { ...bare, targets: [front] }],
  ];
  const first = (id: number, control: Control, patch: Partial<State> = {}) =>
    rig({
      groups: [{ name: "Front", fixtures: id === PAR ? [PAR, BATTEN] : [BATTEN, PAR] }],
      layouts: [
        { name: "Desk", columns: 8, rows: 6, pages: [{ name: "Main", controls: [control] }] },
      ] as State["layouts"],
      ...patch,
    });
  const levels = [
    [BATTEN, 100],
    [PAR, 0],
  ] as const;

  describe.each(forms)("with %s", (_form, control) => {
    // @req US-897, FR-1633, FR-1607
    it.each(levels)("links at the level of fixture %i (%i)", (id, level) => {
      expect(currentLevel(control, first(id, control), [])).toBe(level);
    });

    // @req US-897, FR-1633, FR-1602
    it.each(levels)("is a master at the level of fixture %i (%i)", (id, level) => {
      const choices = masterChoices(first(id, control), WHEELS, "Cyan", {
        target: { type: "Fixture", fixture: WHEELS },
      });
      expect(choices.find((c) => c.label === "Dim")?.level).toBe(level);
    });

    // @req US-897, FR-1633, FR-1045
    it.each(levels)("stands in By control at the level of fixture %i (%i)", (id, level) => {
      const sent = [source("Dim", "Counts", 80)];
      const fixtures = [PAR, BATTEN].map((fixture) => ({
        fixture,
        name: fixture === PAR ? "Par" : "Batten",
        channels: [channel("Intensity", 1, 80, sent)],
      }));
      const props = {
        show: first(id, control),
        send: () => {},
        connected: true,
        report: { query: { Fixtures: { fixtures: [PAR, BATTEN, WHEELS] } }, fixtures },
        onopenfixture: () => {},
      };
      mounted.push(
        mount(SignalFlowByControl as Component<never>, {
          target: document.body,
          props: props as never,
        }),
      );
      flushSync();
      const slider = must(document.querySelector<HTMLInputElement>('[aria-label="Level of Dim"]'));
      expect(Number(slider.value)).toBe(level);
    });
  });

  // @req US-897, FR-1633
  it("is at 100% too after the recall of a scene that holds it as not set", () => {
    const state = first(BATTEN, dim, { recalled_controls: ["Dim"], control_levels: [] });
    expect(currentLevel(dim, state, [])).toBe(100);
  });
});

describe("a scene that holds a fader as not set", () => {
  const scene = {
    name: "Off",
    fade_ms: 2000,
    values: [],
    controls: { Front: 40 },
    unset_controls: ["Dim"],
  } as Scene;
  const part = { type: "Control", name: "Dim" } as const;

  // @req US-897, FR-1633, FR-1134
  it("lists it as a part like one with a level", () => {
    expect(holds(scene, part)).toBe(true);
    expect(partCount(scene)).toBe(2);
    expect(holds(scene, { type: "Control", name: "Haze" })).toBe(false);
  });

  // @req US-897, FR-1633, FR-1134
  it("shows no level for it", () => {
    expect(storedText(scene, part)).not.toBe("");
    expect(storedText(scene, part)).not.toMatch(/\d/);
  });
});

// FR-1560 puts a small DMX value beside the percent. A virtual Intensity has
// no address, so it has none; neither an empty label may stay.
describe("a virtual Intensity shows no DMX value", () => {
  const SPOT = 11;
  /** The small text beside a percent; an empty element counts too. */
  const small = (within: Element) =>
    all("small, .dmxsub", within).map((e) => text(e).replace(/^DMX\s*/, ""));

  /** As `rig`, with a spot whose Intensity has 16 bits, and "Dim" at 50%. */
  function wide(members: number[], patch: Partial<State> = {}): State {
    const spot = {
      ...fixture(SPOT, "Spot", ["Intensity", "Intensity"], 80),
      type_name: "Spot",
      mode: "Fine",
    };
    const details = [null, 0].map((fine_of) => ({ default: 0, fine_of, ranges: [] }));
    const routes = members.map((id) => ({
      fixture: id,
      attribute: "Intensity",
      scale: 100,
      invert: false,
    }));
    return rig({
      fixtures: [...rig().fixtures, spot],
      fixture_types: [
        { name: "Spot", modes: [{ name: "Fine", channels: spot.channels, details }] },
      ] as unknown as State["fixture_types"],
      groups: [{ name: "Front", fixtures: members }],
      group_channels: [
        {
          group: "Front",
          offered: [],
          channels: [
            {
              name: "Intensity",
              kind: "Automatic",
              changed: false,
              attribute: "Intensity",
              routes,
              processing: { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 },
            },
          ],
        },
      ] as State["group_channels"],
      control_levels: [{ control: "Dim", level: 50 }],
      ...patch,
    });
  }

  const toFixture = (id: number): LinkRow => ({
    target: { type: "Fixture", fixture: id },
    drive: intensity,
  });
  const toGroup: LinkRow = { target: front, drive: intensity };
  const toGroupChannel: LinkRow = {
    target: { type: "GroupChannel", group: "Front", channel: "Intensity" },
    drive: { to: "Value" },
  };
  const toSelection: LinkRow = {
    target: { type: "Attribute", attribute: "Intensity" },
    drive: { to: "Value" },
  };

  /** The foot of the card "Dim" on a Live page. */
  function foot(kind: "Fader" | "Knob", rows: LinkRow[], state: State, selection: number[] = []) {
    const control: Control = { ...dim, kind, rows };
    mounted.push(
      mount(LiveControl, {
        target: document.body,
        props: { control, show: state, selection, send: () => {} },
      }),
    );
    flushSync();
    return must(document.querySelector(".cardfoot"));
  }

  describe.each(["Fader", "Knob"] as const)("Live %s", (kind) => {
    // @req US-897, FR-1605, FR-1560
    it.each<[string, LinkRow[], number[]]>([
      ["a fixture", [toFixture(BATTEN)], []],
      ["a group", [toGroup], []],
      ["a group channel", [toGroupChannel], []],
      ["the selection", [toSelection], [BATTEN]],
    ])("shows only the percent for %s", (_target, rows, selection) => {
      const card = foot(kind, rows, wide([BATTEN]), selection);
      expect(text(card.querySelector(".val"))).toBe("50%");
      expect(small(card)).toEqual([]);
    });

    // @req US-897, FR-1605, FR-1560
    it.each<[string, LinkRow[], number[], number[]]>([
      ["a group", [toGroup], [BATTEN, SPOT, PAR], []],
      ["a group channel", [toGroupChannel], [BATTEN, SPOT, PAR], []],
      ["the selection", [toSelection], [], [BATTEN, SPOT, PAR]],
      ["rows to fixtures", [BATTEN, SPOT, PAR].map(toFixture), [], []],
      ["a group channel, then a fixture", [toGroupChannel, toFixture(SPOT)], [BATTEN], []],
    ])(
      "shows the value of the first real Intensity of %s, the virtual one first",
      (_target, rows, members, selection) => {
        // The spot comes before the par in the patch too: 16 bits, not one byte.
        const state = wide(members);
        state.fixtures = [BATTEN, SPOT, PAR, WHEELS].map((id) =>
          must(state.fixtures.find((f) => f.id === id)),
        );
        const card = foot(kind, rows, state, selection);
        expect(text(card.querySelector(".val"))).toBe("50%");
        expect(small(card)).toEqual(["128/0"]);
      },
    );

    // @req US-897, FR-1605, FR-1560
    it("keeps the value of a group whose real Intensity comes first", () => {
      expect(small(foot(kind, [toGroup], wide([PAR, BATTEN])))).toEqual(["128"]);
    });
  });

  /** The rows under "Sources" of the wide sheet for the first fader of a fixture. */
  function sourceRows(id: number, from = report()) {
    const real = id === PAR;
    mounted.push(
      mount(WhySheet, {
        target: document.body,
        props: {
          show: rig(),
          universe: 1,
          fader: {
            addresses: real ? [1] : [],
            attribute: "Intensity",
            max: 255,
            fixtures: [id],
          },
          flow: from,
          report: channels(),
          mode: "side",
          send: () => {},
          onsignalflow: () => {},
          onclose: () => {},
        },
      }),
    );
    flushSync();
    return all(".sources li .value");
  }

  // @req US-897, FR-1605, FR-1560
  it('in the source rows of "Why this value?"', () => {
    const from = report();
    must(from.fixtures.find((f) => f.fixture === BATTEN)?.channels[0]).sources = [
      source("Dim", "Counts", 80),
      source("Side", "Older", 25),
    ];
    const rows = sourceRows(BATTEN, from);
    expect(rows.map(text)).toEqual(["80%", "25%"]);
    expect(rows.map(small)).toEqual([[], []]);
    expect(text(document.body)).not.toContain("DMX");
  });

  // @req US-897, FR-1560
  it('but a real one still does in "Why this value?"', () => {
    expect(sourceRows(PAR).map(small)).toEqual([["204"]]);
  });

  /** The quick attribute Intensity of a fixture at 40%. */
  function quickIntensity(id: number, mode: "sheet" | "side") {
    const state = rig();
    must(state.fixtures.find((f) => f.id === id)).levels = { Intensity: 40, Red: 100 };
    mounted.push(
      mount(FixtureProperties, {
        target: document.body,
        props: {
          show: state,
          id,
          mode,
          send: () => {},
          onsetup: () => {},
          onclose: () => {},
        },
      }),
    );
    flushSync();
    return must(document.querySelector('label.field input[type="range"]')?.closest(".field"));
  }

  // @req US-897, FR-1605, FR-1560
  it.each(["sheet", "side"] as const)("in the quick attributes of a fixture (%s)", (mode) => {
    const field = quickIntensity(BATTEN, mode);
    expect(text(field)).toBe("Intensity 40%");
    expect(small(field)).toEqual([]);
  });

  // @req US-897, FR-1560
  it.each(["sheet", "side"] as const)("but a real one does there (%s)", (mode) => {
    expect(small(quickIntensity(PAR, mode))).toEqual(["102"]);
  });
});
