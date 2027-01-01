// Group faders are sources like Live faders: what the Channels view says about
// them (US-884, US-893; ADR-0185). The state keeps the group faders that send
// in `group_hand`.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import Scenes from "../src/Scenes.svelte";
import ChannelsScreen from "../src/screens/ChannelsScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { channelSource } from "../src/lib/channelsboard";
import { groupChannelText, releaseAllMessages, type Fader } from "../src/lib/channelsview";
import { flowSourceChips, kindColour } from "../src/lib/flowboard";
import { pressMessages } from "../src/lib/controls";
import { midiMessages } from "../src/lib/midi";
import { partKind } from "../src/lib/scenes";
import { scenesView } from "../src/lib/scenesview.svelte";
import type { ChannelsReport } from "../src/protocol/ChannelsReport";
import type { ChannelSource } from "../src/protocol/ChannelSource";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { GroupChannelState } from "../src/protocol/GroupChannelState";
import type { Link } from "../src/protocol/Link";
import type { Scene } from "../src/protocol/Scene";
import type { ScenePart } from "../src/protocol/ScenePart";
import type { State } from "../src/protocol/State";
import { forgetSearches } from "../src/lib/viewbar";
import { liveProps } from "./fixtures/props.svelte";
import { fixture, show } from "./fixtures/show";
import { all, button, click, must, text } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;

beforeEach(() => {
  window.localStorage.clear();
  forgetSearches();
  scenesView.selected = null;
  scenesView.include = [];
});
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

const processing = { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 } as const;

/** A group channel of "Front" that drives the pars and, with `batten`, not fixture 9. */
function groupChannel(
  attribute: "Intensity" | "Red" | "Green" | "Blue",
  batten = false,
): GroupChannelState {
  const routes = [1, 2].map((id) => ({ fixture: id, attribute, scale: 100, invert: false }));
  return {
    name: attribute,
    kind: batten ? "Added" : "Automatic",
    changed: false,
    attribute,
    routes: batten
      ? [...routes, { fixture: 9, attribute: null, scale: 100, invert: false }]
      : routes,
    processing,
  };
}

const sending = (channel: string, level = 40) => ({ group: "Front", channel, level });

/** The group "Front" of two pars and a batten of cyan, magenta and yellow, which has no intensity. */
function rig(patch: Partial<State> = {}): State {
  const base = show();
  return show({
    fixtures: [...base.fixtures, fixture(9, "Batten", ["Cyan", "Magenta", "Yellow"], 40)],
    universes: [{ universe: 1, route: null, values: [], set_channels: [] }],
    groups: [{ name: "Front", fixtures: [1, 2, 9] }],
    group_channels: [
      {
        group: "Front",
        channels: [
          groupChannel("Intensity", true),
          groupChannel("Red"),
          groupChannel("Green"),
          groupChannel("Blue"),
        ],
        offered: [],
      },
    ],
    by_hand: [],
    group_hand: [],
    ...patch,
  });
}

function open(state: State) {
  const sent: ClientMessage[] = [];
  const props = liveProps<{ ctx: ScreenContext }>({
    ctx: {
      show: state,
      send: (m: ClientMessage) => sent.push(m),
      layout: "wide",
      width: 1440,
      height: 900,
      panels: "side",
      selection: [],
      select: () => {},
      open: () => {},
      flow: undefined,
      channels: undefined,
      connected: true,
    } as unknown as ScreenContext,
  });
  mounted = mount(ChannelsScreen as Component<{ ctx: ScreenContext }>, {
    target: document.body,
    props,
  });
  flushSync();
  return { sent, props };
}

const bar = () => must(document.querySelector<HTMLElement>(".viewbar"));
const status = () => text(bar().querySelector('[data-zone="status"]'));
const strip = () => must(document.querySelector<HTMLElement>('section[aria-label="Group Front"]'));
/** One fader of the group strip. */
const fader = (name: string) =>
  must(strip().querySelector<HTMLElement>(`input[aria-label="Front › ${name}"]`)?.closest(".chan"));

describe("a released group fader", () => {
  // @req US-893, FR-1593
  it('is named "not sending" where a value is named', () => {
    expect(groupChannelText(null)).toBe("not sending");
  });

  // @req US-893, FR-1593
  it('says "not sending" after its Release is pressed', () => {
    const { sent, props } = open(rig({ group_hand: [sending("Red")] }));
    expect(text(fader("Red"))).not.toContain("not sending");

    click("Release Front › Red", strip());

    expect(sent).toContainEqual({ type: "ReleaseGroupChannel", group: "Front", channel: "Red" });
    props.ctx.show = rig();
    flushSync();
    expect(text(fader("Red"))).toContain("not sending");
  });
});

describe("a group fader of an attribute that some fixtures lack", () => {
  // @req US-884, FR-1584
  it("names the fixture it leaves alone", () => {
    open(rig({ group_hand: [sending("Intensity")] }));
    // What the fader says, on screen or as a title or label.
    const says = (name: string) =>
      [fader(name), ...all("[title], [aria-label]", fader(name))]
        .flatMap((e) => [e.getAttribute("title"), e.getAttribute("aria-label")])
        .concat(text(fader(name)))
        .join(" | ");

    expect(says("Intensity")).toMatch(/left alone/i);
    expect(says("Intensity")).toContain("Batten");
    expect(says("Red")).not.toMatch(/left alone/i);
  });
});

describe("Release all with group faders", () => {
  const twoByHand = () =>
    rig({
      by_hand: [
        { fixture: 1, attribute: "Intensity" },
        { fixture: 2, attribute: "Intensity" },
      ],
      group_hand: [sending("Red"), sending("Green"), sending("Blue")],
    });

  // @req US-893, FR-1595
  it("counts both in the view bar, releases both and counts none after", () => {
    const { sent, props } = open(twoByHand());
    expect(status()).toContain("2 set by hand · 3 group faders · 0 live");

    click("Release all", bar());

    expect(sent).toContainEqual({ type: "ReleaseByHand", fixtures: [1, 2] });
    for (const channel of ["Red", "Green", "Blue"]) {
      expect(sent).toContainEqual({ type: "ReleaseGroupChannel", group: "Front", channel });
    }
    props.ctx.show = rig();
    flushSync();
    expect(status()).toContain("0 set by hand · 0 group faders · 0 live");
  });

  // @req US-893, FR-1595
  it("is offered while only group faders send, which do not count as set by hand", () => {
    const { sent } = open(rig({ group_hand: [sending("Red"), sending("Green")] }));
    expect(status()).toContain("0 set by hand · 2 group faders · 0 live");
    expect(button("Release all", bar()).disabled).toBe(false);

    click("Release all", bar());

    expect(sent.filter((m) => m.type === "ReleaseGroupChannel")).toHaveLength(2);
  });
});

describe("one group fader", () => {
  // @req US-893, FR-1595
  it("is counted in the singular in the view bar", () => {
    open(rig({ group_hand: [sending("Red")] }));
    expect(status()).toMatch(/0 set by hand · 1 group fader · 0 live$/);
  });
});

describe('a button with the action "Release all channels"', () => {
  const release: Control = {
    name: "Clear",
    kind: "Button",
    x: 1,
    y: 1,
    w: 1,
    h: 1,
    targets: [],
    press: [{ type: "Function", function: "ReleaseAllChannels" }],
  };
  /** DMX channel 7, one fixture channel and one group fader to release. */
  const held = () =>
    rig({
      universes: [{ universe: 1, route: null, values: [], set_channels: [7] }],
      by_hand: [{ fixture: 1, attribute: "Intensity" }],
      group_hand: [sending("Red")],
      layouts: [
        {
          name: "Desk",
          columns: 8,
          rows: 6,
          pages: [{ name: "Show", controls: [release] }],
        },
      ],
    });
  const everything: ClientMessage[] = [
    { type: "ReleaseChannel", universe: 1, channel: 7 },
    { type: "ReleaseByHand", fixtures: [1] },
    { type: "ReleaseGroupChannel", group: "Front", channel: "Red" },
  ];
  /** The messages out of the one frame a press is sent in. */
  const unbatched = (messages: ClientMessage[]) =>
    messages.flatMap((m) => (m.type === "Batch" ? m.messages : [m]));

  const midi = (link: Link) => {
    const input = { device: "d", kind: "Note" as const, channel: 1, number: 1 };
    const event = { kind: "Note" as const, channel: 1, number: 1, value: 127 };
    return unbatched(midiMessages({ input, link }, event, false, held(), []));
  };

  // @req US-893, FR-1595, FR-1054
  it("releases what Release all releases", () => {
    expect(releaseAllMessages(held())).toEqual(everything);
    expect(pressMessages(release, held(), [])).toEqual(everything);
  });

  // @req US-893, FR-1595, FR-1069
  it("does so when a MIDI control presses it", () => {
    expect(midi({ type: "Button", layout: "Desk", control: "Clear" })).toEqual(everything);
  });

  // @req US-893, FR-1595, FR-032
  it("does so as the function of a MIDI control", () => {
    expect(midi({ type: "Function", function: "ReleaseAllChannels" })).toEqual(everything);
  });
});

describe("the group faders among the contents of a scene", () => {
  // The assumed shape of the part and of what a scene stores for it.
  const part = (channel: string) =>
    ({ type: "GroupFader", group: "Front", channel }) as unknown as ScenePart;
  const chorus = {
    name: "Chorus",
    fade_ms: 2000,
    values: [],
    group_faders: [{ group: "Front", channel: "Intensity", level: 70 }],
  } as unknown as Scene;
  const state = (patch: Partial<State> = {}) =>
    rig({
      scenes: [{ name: "Default", fade_ms: 2000, values: [] }, chorus],
      current_scene: "Chorus",
      // Intensity is stored and released, Red sends and is not stored; the
      // others neither.
      group_hand: [sending("Red")],
      ...patch,
    });

  function contents(patch: Partial<State> = {}) {
    const sent: ClientMessage[] = [];
    mounted = mount(Scenes, {
      target: document.body,
      props: { show: state(patch), selection: [], send: (m: ClientMessage) => void sent.push(m) },
    });
    flushSync();
    return sent;
  }
  const rows = () => all(".contents .parts li") as HTMLElement[];
  const row = (name: string) => must(rows().find((li) => text(li).includes(name)));
  const tick = (name: string) => must(row(name).querySelector("input"));

  // @req US-893, FR-1594, FR-1134
  it("lists each that is stored or sends, with its level and tick", () => {
    scenesView.selected = "Chorus";
    contents();

    const names = rows().map(text).join(" | ");
    expect(names).toContain("Front › Intensity");
    expect(names).toContain("Front › Red");
    expect(names).not.toContain("Front › Green");
    expect(text(row("Front › Intensity"))).toContain("70%");
    expect(tick("Front › Intensity").checked).toBe(true);
    expect(tick("Front › Red").checked).toBe(false);
  });

  // @req US-893, FR-1594, FR-1134
  it("unticks and ticks a group fader", () => {
    scenesView.selected = "Chorus";
    const sent = contents();

    expect(rows().map(text).join(" | ")).toContain("Front › Intensity");
    tick("Front › Intensity").click();
    tick("Front › Red").click();

    expect(sent).toEqual([
      { type: "SetScenePart", scene: "Chorus", part: part("Intensity"), on: false },
      { type: "SetScenePart", scene: "Chorus", part: part("Red"), on: true },
    ]);
  });

  // @req US-893, FR-1594, FR-1130
  it("offers a changed one that the scene does not hold for Save", () => {
    contents({ changed_parts: [part("Red")] });

    click("Front › Red");

    expect(scenesView.include).toEqual([part("Red")]);
  });
});

/**
 * What the server sends for a DMX channel that a group fader gives its value.
 * The generated type has no `channel` yet.
 */
const fromFader = (address: number, channel: string) =>
  ({ address, kind: "GroupFader", name: "", group: "Front", channel }) as ChannelSource;

/** Universe 1 with the Red of PAR 1 (address 2) from the group fader. */
const redFromFader = (): ChannelsReport => ({
  universe: 1,
  before: new Array<number>(512).fill(0),
  output: new Array<number>(512).fill(0),
  sources: [fromFader(2, "Red")],
});

describe("the source under a fader that a group fader gives its value", () => {
  const red: Fader = { addresses: [2], attribute: "Red", max: 255, fixtures: [1] };

  // @req US-884, FR-338, FR-1584
  it("is named with its group and group channel, as a group channel", () => {
    expect(channelSource(redFromFader(), red, false, rig())).toEqual({
      text: "Front › Red",
      kind: "group",
    });
  });

  // @req US-884, FR-338, FR-1584
  it("is shown in the Channels view in the colour of group channels", () => {
    const { props } = open(rig({ group_hand: [sending("Red")] }));
    props.ctx = { ...props.ctx, channels: redFromFader() };
    flushSync();

    const why = all('button[title="Why this value?"]') as HTMLElement[];
    const named = why.filter((b) => text(b) !== "");

    expect(named.map(text)).toEqual(["Front › Red"]);
    expect(named[0]?.getAttribute("style")).toContain("var(--kind-group-channel)");
  });
});

describe("a group fader elsewhere", () => {
  // @req US-884, FR-374, FR-1584
  it("is named where it overrules a control", () => {
    const source = (kind: "Control" | "GroupFader", counts: boolean) => ({
      kind,
      name: kind === "Control" ? "Live" : "",
      group: "Front",
      channel: "Red",
      sent: 50,
      level: 50,
      counts,
    });
    const channel = {
      attribute: "Red",
      sources: [source("Control", false), source("GroupFader", true)],
    } as unknown as FlowChannel;

    const chips = flowSourceChips(channel, "Live");

    expect(chips.map((c) => c.name)).toEqual(["Live · overruled by Front › Red"]);
  });

  // @req US-884, FR-374, FR-1483
  it("has the colour of group channels", () => {
    expect(kindColour("GroupFader")).toBe("var(--kind-group-channel)");
  });

  // @req US-893, FR-1594, FR-1134
  it('is called a "group fader" among the parts of a scene', () => {
    expect(partKind({ type: "GroupFader", group: "Front", channel: "Red" })).toBe("group fader");
  });
});

/** The text of an element and what it says to assistive technology, without titles. */
function readable(within: Element): string {
  const elements = [within, ...all("*", within)];
  const described = elements
    .flatMap((e) => (e.getAttribute("aria-describedby") ?? "").split(/\s+/))
    .map((id) => text(id ? document.getElementById(id) : null));
  const labels = elements.flatMap((e) => [
    e.getAttribute("aria-label"),
    e.getAttribute("aria-description"),
  ]);
  return [text(within), ...described, ...labels].join(" | ");
}

describe("the fixtures a group fader leaves alone", () => {
  // @req US-884, FR-1584
  it("can be read without hovering", () => {
    open(rig({ group_hand: [sending("Intensity")] }));

    expect(readable(fader("Intensity"))).toMatch(/left alone/i);
    expect(readable(fader("Intensity"))).toContain("Batten");
    expect(readable(fader("Red"))).not.toMatch(/left alone/i);
  });
});

describe("a released group fader that only another scene stores", () => {
  const scene = (name: string, held: boolean) =>
    ({
      name,
      fade_ms: 2000,
      values: [],
      group_faders: held ? [{ group: "Front", channel: "Intensity", level: 70 }] : [],
    }) as unknown as Scene;

  function contentsOf(selected: string) {
    scenesView.selected = selected;
    mounted = mount(Scenes, {
      target: document.body,
      props: {
        show: rig({
          scenes: [scene("Default", false), scene("Chorus", false), scene("Verse", true)],
          current_scene: "Chorus",
        }),
        selection: [],
        send: () => {},
      },
    });
    flushSync();
    const rows = all(".contents .parts li") as HTMLElement[];
    const row = must(rows.find((li) => text(li).includes("Front › Intensity")));
    return { row, tick: must(row.querySelector("input")) };
  }

  // @req US-893, FR-1594, FR-1134
  it("cannot be ticked, and says why", () => {
    const { row, tick } = contentsOf("Chorus");

    expect(tick.disabled).toBe(true);
    const titles = [row, ...all("[title]", row)].map((e) => e.getAttribute("title"));
    expect([readable(row), ...titles].join(" | ")).toContain("not sending");
  });

  // @req US-893, FR-1594, FR-1134
  it("can still be unticked in the scene that holds it", () => {
    const { tick } = contentsOf("Verse");

    expect(tick.checked).toBe(true);
    expect(tick.disabled).toBe(false);
  });
});
