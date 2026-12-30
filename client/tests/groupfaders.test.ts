// Group faders are sources like Live faders: what the Channels view says about
// them (US-884, US-893; ADR-0185). The state keeps the group faders that send
// in `group_hand`.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import Scenes from "../src/Scenes.svelte";
import ChannelsScreen from "../src/screens/ChannelsScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { groupChannelText, releaseAllMessages } from "../src/lib/channelsview";
import { pressMessages } from "../src/lib/controls";
import { midiMessages } from "../src/lib/midi";
import { scenesView } from "../src/lib/scenesview.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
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

/** The group "Front" of two pars and a batten without intensity, nothing by hand. */
function rig(patch: Partial<State> = {}): State {
  const base = show();
  return show({
    fixtures: [...base.fixtures, fixture(9, "Batten", ["Red", "Green", "Blue"], 40)],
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
    expect(status()).toContain("2 set by hand · 3 group faders");

    click("Release all", bar());

    expect(sent).toContainEqual({ type: "ReleaseByHand", fixtures: [1, 2] });
    for (const channel of ["Red", "Green", "Blue"]) {
      expect(sent).toContainEqual({ type: "ReleaseGroupChannel", group: "Front", channel });
    }
    props.ctx.show = rig();
    flushSync();
    expect(status()).toContain("0 set by hand · 0 group faders");
  });

  // @req US-893, FR-1595
  it("is offered while only group faders send, which do not count as set by hand", () => {
    const { sent } = open(rig({ group_hand: [sending("Red"), sending("Green")] }));
    expect(status()).toContain("0 set by hand · 2 group faders");
    expect(button("Release all", bar()).disabled).toBe(false);

    click("Release all", bar());

    expect(sent.filter((m) => m.type === "ReleaseGroupChannel")).toHaveLength(2);
  });
});

describe("one group fader", () => {
  // @req US-893, FR-1595
  it("is counted in the singular in the view bar", () => {
    open(rig({ group_hand: [sending("Red")] }));
    expect(status()).toMatch(/0 set by hand · 1 group fader$/);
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
