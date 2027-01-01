// The output in percent with the DMX value small below (US-800) and the ghost
// mark of the group channel faders (US-801; ADR-0150).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import FixtureProperties from "../src/FixtureProperties.svelte";
import GroupMixer from "../src/GroupMixer.svelte";
import LiveControl from "../src/components/LiveControl.svelte";
import SignalFlow from "../src/SignalFlow.svelte";
import SignalFlowByControl from "../src/SignalFlowByControl.svelte";
import WhySheet from "../src/WhySheet.svelte";
import PhoneChannels from "../src/phone/PhoneChannels.svelte";
import ChannelsScreen from "../src/screens/ChannelsScreen.svelte";
import { groupGhost } from "../src/lib/channelsview";
import { flowOutput } from "../src/lib/flowboard";
import { forgetSearches } from "../src/lib/viewbar";
import type { ChannelsReport } from "../src/protocol/ChannelsReport";
import type { Control } from "../src/protocol/Control";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { FlowReport } from "../src/protocol/FlowReport";
import type { State } from "../src/protocol/State";
import { desk, flows } from "./fixtures/bycontrol";
import { must } from "./fixtures/dom";
import { channel, flowReport, flowShow, source } from "./fixtures/flow";
import { liveProps } from "./fixtures/props.svelte";
import { fixture, show } from "./fixtures/show";

let mounted: Record<string, unknown> | undefined;
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
  localStorage.clear();
  forgetSearches();
});

function render<P extends Record<string, unknown>>(component: Component<P>, initial: P) {
  const props = liveProps(initial);
  mounted = mount(component, { target: document.body, props });
  flushSync();
  return props;
}

/** The first channel of Wash 2 in the report. */
function washChannel(report: FlowReport): FlowChannel {
  const found = report.fixtures[1]?.channels[0];
  if (!found) throw new Error("no channel");
  return found;
}
const text = (e: Element | null | undefined) => (e?.textContent ?? "").replace(/\s+/g, " ").trim();
const one = (selector: string, within: ParentNode = document.body): HTMLElement => {
  const found = within.querySelector<HTMLElement>(selector);
  if (!found) throw new Error(`nothing matches ${selector}`);
  return found;
};

describe("the output of a fixture channel", () => {
  // @req US-800, FR-1400
  it("is a whole percent of full with the DMX value beside it", () => {
    const out = (dmx: number[]) =>
      flowOutput(channel("Intensity", 1, 0, [], { dmx, addresses: dmx }));
    expect(out([156])).toMatchObject({ value: "61%", dmx: "156", meter: 61 });
    expect(out([128, 0])).toMatchObject({ value: "50%", dmx: "128/0", meter: 50 });
  });

  // @req US-800, FR-1400, FR-1402
  it("shows in By fixture under the heading OUTPUT and follows the report", () => {
    const report = flowReport();
    // Wash 2: Wash 1 has no sources, so that its channels are hidden.
    washChannel(report).dmx = [156];
    const props = render(SignalFlow, {
      show: flowShow(),
      send: () => {},
      report,
      connected: true,
      phone: false,
      open: () => {},
    });
    const card = () => one('article section[aria-label$="· Intensity"]');
    expect(text(one(".out .value", card()))).toBe("61%");
    expect(text(one(".out .dmxsub", card()))).toBe("156");
    const head = [...one("article .columns").querySelectorAll("span")].map(text);
    expect(head).toContain("Output");
    expect(head).not.toContain("DMX output");

    const next = flowReport();
    washChannel(next).dmx = [255];
    props.report = next;
    flushSync();
    expect(text(one(".out .value", card()))).toBe("100%");
    expect(text(one(".out .dmxsub", card()))).toBe("255");
  });

  // @req US-800, FR-1401
  it("shows in the OUTPUT column of By control and leaves SENDS alone", () => {
    render(SignalFlowByControl, {
      show: desk(),
      send: () => {},
      report: { query: { Fixtures: { fixtures: [1, 2, 3] } }, fixtures: flows() },
      connected: true,
    });
    const row = one("article .out");
    expect(text(one(".sends", row))).toBe("80%");
    expect(text(one(".output .value", row))).toBe("80%");
    expect(text(one(".output .dmxsub", row))).toBe("204");
  });
});

const fader = {
  addresses: [21],
  attribute: "Intensity" as const,
  max: 255 as const,
  fixtures: [1],
};

function report(output: number, address: number): ChannelsReport {
  const values = new Array<number>(512).fill(0);
  values[address - 1] = output;
  return { universe: 1, before: values, output: values, sources: [] };
}

function why(dmx: number) {
  const flow = flowReport();
  flow.fixtures = [
    {
      fixture: 1,
      name: "Wash 1",
      channels: [channel("Intensity", 21, 27, [source("Fader 1", "Counts", 27)], { dmx: [dmx] })],
    },
  ];
  return flow;
}

describe('the sheet "Why this value?"', () => {
  // @req US-800, FR-1403
  it("shows the percent with the DMX value small on a wide screen", () => {
    render(WhySheet, {
      show: flowShow(),
      universe: 1,
      fader,
      flow: why(69),
      report: report(69, 21),
      mode: "side" as const,
      send: () => {},
      onsignalflow: () => {},
      onclose: () => {},
    });
    const out = one(".outputline");
    expect(text(one(".pctvalue", out))).toBe("27%");
    expect(text(one("small", out))).toBe("DMX 69");
    expect(text(document.body)).not.toContain("DMX value sent");
  });

  // @req US-800, FR-1403
  it("does so for a channel that no fixture uses", () => {
    render(WhySheet, {
      show: flowShow(),
      universe: 1,
      fader: { addresses: [200], attribute: null, max: 255 as const, fixtures: [] },
      flow: undefined,
      report: report(69, 200),
      mode: "side" as const,
      send: () => {},
      onsignalflow: () => {},
      onclose: () => {},
    });
    expect(text(one(".outputline .pctvalue"))).toBe("27%");
    expect(text(one(".outputline small"))).toBe("DMX 69");
  });
});

const phoneShow = () => flowShow();
const phoneContext = (patch: Record<string, unknown> = {}) => ({
  show: phoneShow(),
  send: () => {},
  selection: [],
  connected: true,
  channels: report(69, 21),
  flow: why(69),
  open: () => {},
  ...patch,
});

describe("Channels on the phone", () => {
  // @req US-800, FR-1404
  it("shows the percent with the value from 0 to 255 small below", () => {
    render(PhoneChannels as unknown as Component<Record<string, unknown>>, {
      ctx: phoneContext(),
    });
    const row = must(one('input[aria-label="Wash 1 Intensity"]').parentElement);
    expect(text(one(".val .pctvalue", row))).toBe("27%");
    expect(text(one(".val small", row))).toBe("69");
  });

  // @req US-800, FR-1404, FR-1560
  it.each([32768, 32769])("shows a 16-bit value as coarse and fine (%i)", (value) => {
    const s = show({
      fixture_types: [
        {
          name: "Spot",
          modes: [
            {
              name: "Standard",
              channels: ["Pan", "Pan"],
              details: [
                { default: 0, fine_of: null, ranges: [] },
                { default: 0, fine_of: 0, ranges: [] },
              ],
            },
          ],
        } as unknown as State["fixture_types"][number],
      ],
      fixtures: [fixture(1, "Head", ["Pan", "Pan"], 1)],
    });
    const values = new Array<number>(512).fill(0);
    values[0] = value >> 8;
    values[1] = value & 255;
    render(PhoneChannels as unknown as Component<Record<string, unknown>>, {
      ctx: phoneContext({
        show: s,
        channels: { universe: 1, before: values, output: values, sources: [] },
      }),
    });
    expect(text(one(".val .pctvalue"))).toBe("50%");
    expect(text(one(".val small"))).toBe(`128/${value & 255}`);
  });

  // @req US-800, FR-1403
  it("names the percent in the title of the sheet", () => {
    render(PhoneChannels as unknown as Component<Record<string, unknown>>, {
      ctx: phoneContext(),
    });
    one('[aria-label="Why does Intensity 21 have this value?"]').click();
    flushSync();
    expect(text(document.body)).toContain("Why 27%?");
    expect(text(one(".dmx"))).toBe("27% DMX 69");
  });
});

/** The group "Front wash" with the group channel Intensity, released or sending. */
function groupShow(hand: number | null): State {
  return flowShow({
    group_channels: [
      {
        group: "Front wash",
        channels: [
          {
            name: "Intensity",
            kind: "Automatic",
            changed: false,
            attribute: "Intensity",
            routes: [
              { fixture: 1, attribute: "Intensity", scale: 100, invert: false },
              { fixture: 2, attribute: "Intensity", scale: 100, invert: false },
            ],
            processing: { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 },
          },
        ],
        offered: [],
      },
    ],
    group_hand: hand === null ? [] : [{ group: "Front wash", channel: "Intensity", level: hand }],
  } as Partial<State>);
}

const levels = (low: number, high: number): ChannelsReport => ({
  ...report(0, 1),
  group_levels: [{ group: "Front wash", channel: "Intensity", low, high }],
});

describe("the ghost mark of a group channel", () => {
  // @req US-801, FR-1405
  it("is at the level of the members where it differs from the fader's own value", () => {
    const mark = (r: ChannelsReport | undefined, own: number | null) =>
      groupGhost(r?.group_levels, "Front wash", "Intensity", own);
    expect(mark(levels(100, 100), null)).toEqual({ low: 100, high: 100, text: "100%" });
    expect(mark(levels(20, 80), null)).toEqual({ low: 20, high: 80, text: "20% to 80%" });
    expect(mark(levels(20, 80), 50)).toEqual({ low: 20, high: 80, text: "20% to 80%" });
    expect(mark(levels(50, 50), 50)).toBeUndefined();
    expect(mark(levels(49.8, 50.2), 50)).toBeUndefined();
    expect(mark(levels(0, 0), null)).toEqual({ low: 0, high: 0, text: "0%" });
    expect(mark(undefined, null)).toBeUndefined();
    expect(mark({ ...report(0, 1) }, null)).toBeUndefined();
  });

  const open = (channels: ChannelsReport, hand: number | null = null) =>
    render(ChannelsScreen as unknown as Component<Record<string, unknown>>, {
      ctx: {
        show: groupShow(hand),
        send: () => {},
        layout: "wide",
        width: 1440,
        height: 900,
        panels: "side",
        selection: [],
        select: () => {},
        open: () => {},
        flow: undefined,
        channels,
        connected: true,
      },
    });
  const strip = () => one('section[aria-label="Group Front wash"]');

  // @req US-801, US-893, FR-1405, FR-1593
  it("shows on the group strip of Channels beside not sending and moves with the level", () => {
    const props = open(levels(100, 100));
    expect(text(strip())).toContain("not sending");
    expect(text(strip())).not.toContain("not set");
    const mark = one(".ghostmark", strip());
    expect(mark.getAttribute("aria-label")).toBe("Output 100%");
    expect(mark.dataset.low).toBe("100");
    (props.ctx as { channels: ChannelsReport }).channels = levels(20, 80);
    flushSync();
    expect(one(".ghostmark", strip()).getAttribute("aria-label")).toBe("Output 20% to 80%");
    expect(one(".ghostmark", strip()).dataset.high).toBe("80");
  });

  // @req US-801, FR-1405
  it("is hidden where it equals the value of the group fader", () => {
    open(levels(50, 50), 50);
    expect(strip().querySelector(".ghostmark")).toBeNull();
  });

  // @req US-801, US-893, FR-1406, FR-1593
  it("shows on the fader of the chosen group channel, which is not set by hand", () => {
    render(GroupMixer as unknown as Component<Record<string, unknown>>, {
      show: groupShow(null),
      send: () => {},
      levels: levels(20, 80).group_levels,
    });
    const press = (name: RegExp) => {
      must([...document.querySelectorAll("button")].find((b) => name.test(text(b)))).click();
      flushSync();
    };
    press(/channels?$/);
    press(/^Intensity/);
    const mark = one(".ghostmark");
    expect(mark.getAttribute("aria-label")).toBe("Output 20% to 80%");
    const fader = must(mark.closest("label"));
    expect(fader.textContent).not.toMatch(/set by hand/i);
    expect(fader.textContent).toContain("Release");
    expect(fader.textContent).toContain("not sending");
  });
});

describe("percent first, DMX value small", () => {
  const open = (s: State, channels: ChannelsReport) =>
    render(ChannelsScreen as unknown as Component<Record<string, unknown>>, {
      ctx: {
        show: s,
        send: () => {},
        layout: "wide",
        width: 1440,
        height: 900,
        panels: "side",
        selection: [],
        select: () => {},
        open: () => {},
        flow: undefined,
        channels,
        connected: true,
      },
    });
  const strip = () => one('section[aria-label="Group Front wash"]');
  const slide = (input: HTMLElement, value: number) => {
    (input as HTMLInputElement).value = String(value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
  };

  // @req FR-1560
  it("shows a fixture channel of Channels in percent with the DMX value below", () => {
    open(flowShow(), report(69, 21));
    const chan = must(one('input[aria-label="Channel 21 Intensity"]').closest("div.chan"));
    expect(text(one(".val", chan))).toBe("27%");
    expect(text(one(".dmxsub", chan))).toBe("69");
  });

  // @req FR-1560
  it.each([32768, 32769])("shows a 16-bit channel of Channels as coarse and fine (%i)", (value) => {
    const s = show({
      fixture_types: [
        {
          name: "Spot",
          modes: [
            {
              name: "Standard",
              channels: ["Pan", "Pan"],
              details: [
                { default: 0, fine_of: null, ranges: [] },
                { default: 0, fine_of: 0, ranges: [] },
              ],
            },
          ],
        } as unknown as State["fixture_types"][number],
      ],
      fixtures: [fixture(1, "Head", ["Pan", "Pan"], 1)],
    });
    const values = new Array<number>(512).fill(0);
    values[0] = value >> 8;
    values[1] = value & 255;
    open(s, { universe: 1, before: values, output: values, sources: [] });
    expect(text(one(".chan .val"))).toBe("50%");
    expect(text(one(".chan .dmxsub"))).toBe(`128/${value & 255}`);
  });

  // @req FR-1560
  it("shows a group channel in percent that follows the held fader", () => {
    open(groupShow(50), levels(50, 50));
    const chan = () => strip();
    const tintBefore = one(".chan", chan()).getAttribute("style");
    expect(text(one(".val", chan()))).toBe("50%");
    expect(text(one(".dmxsub", chan()))).toBe("127");
    slide(one('input[aria-label="Front wash › Intensity"]'), 255);
    expect(text(one(".val", chan()))).toBe("100%");
    expect(text(one(".dmxsub", chan()))).toBe("255");
    expect(one(".chan", chan()).getAttribute("style")).not.toBe(tintBefore);
  });

  // @req FR-1560
  it("shows the group channel fader of the group mixer the same way", () => {
    render(GroupMixer as unknown as Component<Record<string, unknown>>, {
      show: groupShow(50),
      send: () => {},
    });
    const press = (name: RegExp) => {
      must([...document.querySelectorAll("button")].find((b) => name.test(text(b)))).click();
      flushSync();
    };
    press(/channels?$/);
    press(/^Intensity/);
    const out = one(".byhand output");
    expect(text(one(".pctvalue", out))).toBe("50%");
    expect(text(one("small", out))).toBe("127");
  });

  // @req FR-1560
  it("shows the faders of a Live colour mixer in percent with the DMX value below", () => {
    render(LiveControl as unknown as Component<Record<string, unknown>>, {
      control: {
        name: "Mixer",
        kind: "ColourMixer",
        mixer: "Rgb",
        x: 1,
        y: 1,
        w: 2,
        h: 3,
      } as Control,
      show: flowShow(),
      selection: [],
      send: () => {},
    });
    const input = one('input[aria-label="Red"]');
    slide(input, 128);
    const label = must(input.parentElement);
    expect(text(one(".pctvalue", label))).toBe("50%");
    expect(text(one(".dmxsub", label))).toBe("128");
  });
});

describe("percent and subordinate DMX values", () => {
  const meter: Control = { name: "Wash", kind: "Fader", x: 1, y: 1, w: 1, h: 3 };
  const live = (control: Control, state: State, selection: number[] = []) => {
    render(LiveControl, { control, show: state, selection, send: () => {} });
    return one(".cardfoot .val");
  };
  const secondary = (row: Element) =>
    [...row.querySelectorAll("small, .dmxsub")].map((e) => text(e).replace(/^DMX\s*/, ""));

  // @req US-910, FR-1560
  it.each(["Fader", "Knob"] as const)(
    "shows the Live %s position as percent with a smaller byte",
    (kind) => {
      const control: Control = {
        ...meter,
        kind,
        rows: [
          {
            target: { type: "Fixture", fixture: 1 },
            drive: { to: "Attribute", attribute: "Intensity" },
          },
        ],
      };
      const value = live(control, show({ control_levels: [{ control: "Wash", level: 61.2 }] }));
      expect(text(value)).toContain("61%");
      expect(secondary(must(value.closest(".cardfoot")))).toEqual(["156"]);
    },
  );

  function mixedWidths(level = 50) {
    const narrow = fixture(1, "Narrow", ["Intensity", "Pan"], 1);
    const wide = fixture(2, "Wide", ["Intensity", "Intensity", "Pan", "Pan"], 3);
    wide.mode = "Fine";
    const state = show({
      fixtures: [narrow, wide],
      groups: [{ name: "Heads", fixtures: [2] }],
      group_channels: [
        {
          group: "Heads",
          offered: [],
          channels: [
            {
              name: "Pan",
              kind: "Automatic",
              changed: false,
              attribute: "Pan",
              routes: [{ fixture: 2, attribute: "Pan", scale: 100, invert: false }],
              processing: { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 },
            },
          ],
        },
      ],
      control_levels: [{ control: "Wash", level }],
    });
    must(state.fixture_types[0]).modes = [narrow, wide].map((head) => ({
      name: head.mode,
      channels: head.channels,
      details: head.channels.map((_, i) => ({
        default: 0,
        fine_of: head === wide && i % 2 === 1 ? i - 1 : null,
        ranges: [],
      })),
    }));
    return state;
  }

  // @req US-910, FR-1560
  it("keeps a single DMX channel at one byte even with a 16-bit fixture selected", () => {
    const value = live(
      {
        ...meter,
        rows: [{ target: { type: "Channel", universe: 1, channel: 20 }, drive: { to: "Value" } }],
      },
      mixedWidths(),
      [2],
    );
    expect(text(value)).toBe("50%");
    expect(secondary(must(value.closest(".cardfoot")))).toEqual(["128"]);
  });

  // @req US-910, FR-1560
  it("reads the Pan width from the fixture in the linked group channel", () => {
    const value = live(
      {
        ...meter,
        rows: [
          {
            target: { type: "GroupChannel", group: "Heads", channel: "Pan" },
            drive: { to: "Value" },
          },
        ],
      },
      mixedWidths(),
    );
    expect(text(value)).toBe("50%");
    expect(secondary(must(value.closest(".cardfoot")))).toEqual(["128/0"]);
  });

  // @req US-910, FR-1560
  it("uses the first linked fixture's Pan width even when it comes last in the patch", () => {
    const value = live(
      {
        ...meter,
        rows: [2, 1].map((id) => ({
          target: { type: "Fixture", fixture: id },
          drive: { to: "Attribute", attribute: "Pan" },
        })),
      },
      // The engine rounds this f32 half-step to 3118, the double would give 3117.
      mixedWidths(4.757),
    );
    expect(text(value)).toBe("5%");
    expect(secondary(must(value.closest(".cardfoot")))).toEqual(["12/46"]);
  });

  // @req US-910, FR-1560
  it("keeps a master-only fader in percent without a DMX value", () => {
    const value = live(
      meter,
      show({
        control_levels: [{ control: "Wash", level: 61 }],
        masters: [
          {
            input: { from: "Control", control: "Wash" },
            target: { type: "Fixture", fixture: 1 },
            attribute: "Intensity",
          },
        ],
      }),
    );
    expect(text(value)).toBe("61%");
    expect(secondary(must(value.closest(".cardfoot")))).toEqual([]);
  });

  // @req US-910, FR-1560
  it("keeps Speed above 100% without a DMX value", () => {
    const value = live(
      { ...meter, behaviour: "Speed", targets: [{ type: "Effect", name: "Strobe" }] },
      show({ control_levels: [{ control: "Wash", level: 150 }] }),
    );
    expect(text(value)).toBe("150%");
    expect(secondary(must(value.closest(".cardfoot")))).toEqual([]);
  });

  // @req US-910, FR-1560
  it("shows each 16-bit Why source before masters, independently of the final output", () => {
    const flow = why(0);
    must(flow.fixtures[0]).channels = [
      channel(
        "Intensity",
        21,
        50,
        [source("Front", "Counts", 50, { sent: 90 }), source("Side", "Older", 25)],
        { addresses: [21, 22], dmx: [64, 0] },
      ),
    ];
    render(WhySheet, {
      show: flowShow(),
      universe: 1,
      fader: { ...fader, addresses: [21, 22], max: 65535 as const },
      flow,
      report: undefined,
      mode: "side" as const,
      send: () => {},
      onsignalflow: () => {},
      onclose: () => {},
    });
    const rows = [...document.querySelectorAll(".sources li")];
    expect(text(rows[0])).toContain("50%");
    expect(text(rows[1])).toContain("25%");
    expect(rows.map(secondary)).toEqual([["128/0"], ["64/0"]]);
    expect(text(one(".outputline small"))).toBe("DMX 64/0");
  });

  // @req US-910, FR-1560
  it("shows Quick attributes with coarse/fine for Pan and individual bytes for the other attributes", () => {
    const head = fixture(
      1,
      "Head",
      ["Intensity", "Red", "Green", "Blue", "Pan", "Pan", "Tilt"],
      1,
      { Intensity: 27, Red: 100, Green: 20, Blue: 40, Pan: 50, Tilt: 75 },
    );
    const state = show({ fixtures: [head] });
    const mode = must(state.fixture_types[0]?.modes[0]);
    mode.channels = head.channels;
    mode.details = head.channels.map((_, i) => ({
      default: 0,
      fine_of: i === 5 ? 4 : null,
      ranges: [],
    }));
    render(FixtureProperties, {
      show: state,
      id: 1,
      mode: "side" as const,
      send: () => {},
      onsetup: () => {},
      onclose: () => {},
    });
    const intensity = must(one('input[type="range"]').closest(".field"));
    expect(text(intensity)).toContain("27%");
    expect(secondary(intensity)).toEqual(["69"]);
    const colour = must(one(".swatches").closest(".field"));
    expect(text(colour)).toMatch(/100%.*20%.*40%/);
    expect(secondary(colour)).toEqual(["255", "51", "102"]);
    const position = must(one('[aria-label="Position"]').closest(".field"));
    expect(text(position)).toMatch(/50%.*75%/);
    expect(secondary(position)).toEqual(["128/0", "191"]);
  });
});
