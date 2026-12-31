// Releasing also ends what faders and knobs sent live to the selected fixtures
// (US-898, FR-1612). The state lists these channels in `live`, in the shape of
// `by_hand`.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import FixtureProperties from "../src/FixtureProperties.svelte";
import PhoneChannels from "../src/phone/PhoneChannels.svelte";
import ChannelsScreen from "../src/screens/ChannelsScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { releaseAllMessages, releaseFixtureMessages } from "../src/lib/channelsview";
import { pressMessages } from "../src/lib/controls";
import { midiMessages } from "../src/lib/midi";
import { forgetSearches } from "../src/lib/viewbar";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { HandSet } from "../src/protocol/HandSet";
import type { State } from "../src/protocol/State";
import { show } from "./fixtures/show";
import { button, click, must, text } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;

beforeEach(() => {
  window.localStorage.clear();
  forgetSearches();
});
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

/** Nothing set by hand and no group fader; `live` lists the live sends. */
function rig(live: HandSet[], patch: Partial<State> = {}): State {
  return show({
    universes: [{ universe: 1, route: null, values: [], set_channels: [] }],
    by_hand: [],
    group_hand: [],
    ...patch,
    live,
  } as unknown as Partial<State>);
}

/** Par 1 has its Red on DMX address 2. */
const red: HandSet = { fixture: 1, attribute: "Red" };
const parTwo: HandSet = { fixture: 2, attribute: "Intensity" };

/** The messages out of the one frame a press is sent in. */
const unbatched = (messages: ClientMessage[]) =>
  messages.flatMap((m) => (m.type === "Batch" ? m.messages : [m]));

/** The fixtures of every ReleaseByHand message, ascending. */
const released = (messages: ClientMessage[]) =>
  unbatched(messages)
    .flatMap((m) => (m.type === "ReleaseByHand" ? m.fixtures : []))
    .sort((a, b) => a - b);

function context(state: State, sent: ClientMessage[]): ScreenContext {
  return {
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
  } as unknown as ScreenContext;
}

function open(component: unknown, state: State) {
  const sent: ClientMessage[] = [];
  mounted = mount(component as Component<{ ctx: ScreenContext }>, {
    target: document.body,
    props: { ctx: context(state, sent) },
  });
  flushSync();
  return sent;
}

describe("the release messages", () => {
  // @req US-898, FR-1612
  it("releases a fixture that only has a live send", () => {
    expect(releaseFixtureMessages(rig([red]), 1)).toEqual([
      { type: "ReleaseByHand", fixtures: [1] },
    ]);
    expect(releaseFixtureMessages(rig([red]), 2)).toEqual([]);
  });

  // @req US-898, FR-1612
  it("releases all with only live sends", () => {
    const messages = releaseAllMessages(rig([red, parTwo]));

    expect(released(messages)).toEqual([1, 2]);
    expect(messages.map((m) => m.type)).not.toContain("ReleaseChannel");
  });

  // @req US-898, FR-1612, FR-1595
  it("releases the fixtures set by hand and those with a live send, each once", () => {
    const state = rig([red, parTwo], {
      by_hand: [{ fixture: 1, attribute: "Intensity" }],
      group_hand: [{ group: "Pars", channel: "Red", level: 40 }],
    });
    const messages = releaseAllMessages(state);
    expect(released(messages)).toEqual([1, 2]);
    expect(messages).toContainEqual({
      type: "ReleaseGroupChannel",
      group: "Pars",
      channel: "Red",
    });
  });
});

describe('the button action "Release all channels"', () => {
  const clear: Control = {
    name: "Clear",
    kind: "Button",
    x: 1,
    y: 1,
    w: 1,
    h: 1,
    targets: [],
    press: [{ type: "Function", function: "ReleaseAllChannels" }],
  };
  const state = () =>
    rig([red], {
      layouts: [
        { name: "Desk", columns: 8, rows: 6, pages: [{ name: "Show", controls: [clear] }] },
      ],
    });

  // @req US-898, FR-1612, FR-1054
  it("ends live sends", () => {
    expect(released(pressMessages(clear, state(), []))).toEqual([1]);
  });

  // @req US-898, FR-1612, FR-1069
  it("ends live sends when a MIDI control runs it", () => {
    const input = { device: "d", kind: "Note" as const, channel: 1, number: 1 };
    const event = { kind: "Note" as const, channel: 1, number: 1, value: 127 };
    const link = { type: "Function" as const, function: "ReleaseAllChannels" as const };
    expect(released(midiMessages({ input, link }, event, false, state(), []))).toEqual([1]);
  });
});

const bar = () => must(document.querySelector<HTMLElement>(".viewbar"));
const status = () => text(bar().querySelector('[data-zone="status"]'));

describe("the Channels view", () => {
  // @req US-898, FR-1612
  it("counts the live sends in the view bar", () => {
    open(
      ChannelsScreen,
      rig([red], {
        by_hand: [
          { fixture: 1, attribute: "Intensity" },
          { fixture: 2, attribute: "Intensity" },
        ],
        group_hand: ["Red", "Green", "Blue"].map((channel) => ({
          group: "Pars",
          channel,
          level: 40,
        })),
      }),
    );
    expect(status()).toMatch(/2 set by hand · 3 group faders · 1 live$/);
  });

  // @req US-898, FR-1612
  it("shows the live number also when it is zero", () => {
    open(ChannelsScreen, rig([]));
    expect(status()).toMatch(/0 set by hand · 0 group faders · 0 live$/);
    expect(button("Release all", bar()).disabled).toBe(true);
  });

  // @req US-898, FR-1612
  it("counts a channel that is set by hand and live in both numbers", () => {
    open(ChannelsScreen, rig([red], { by_hand: [red] }));
    expect(status()).toMatch(/1 set by hand · 0 group faders · 1 live$/);
  });

  // @req US-898, FR-1612
  it("offers Release all when only a live send exists", () => {
    const sent = open(ChannelsScreen, rig([red]));
    expect(button("Release all", bar()).disabled).toBe(false);

    click("Release all", bar());

    expect(released(sent)).toEqual([1]);
  });

  // @req US-898, FR-1612, FR-341
  it("offers Release on the channel with a live send and only there", () => {
    const sent = open(ChannelsScreen, rig([red]));
    expect(document.querySelector('[aria-label="Release channel 1"]')).toBeNull();

    click("Release channel 2");

    expect(sent).toContainEqual({ type: "ReleaseChannel", universe: 1, channel: 2 });
  });
});

describe("the property panel of a fixture", () => {
  // @req US-898, FR-1612, FR-342
  it('offers "Release this fixture" when it only has a live send', () => {
    const sent: ClientMessage[] = [];
    mounted = mount(FixtureProperties, {
      target: document.body,
      props: {
        show: rig([red]),
        id: 1,
        mode: "side",
        send: (m: ClientMessage) => void sent.push(m),
        onsetup: () => {},
        onclose: () => {},
      },
    });
    flushSync();
    expect(button("Release this fixture").disabled).toBe(false);

    click("Release this fixture");

    expect(sent).toEqual([{ type: "ReleaseByHand", fixtures: [1] }]);
  });
});

describe("the phone", () => {
  // @req US-898, FR-1612
  it("offers Release all when only a live send exists", () => {
    const sent = open(PhoneChannels, rig([red]));

    click("Release all");

    expect(released(sent)).toEqual([1]);
  });

  // @req US-898, FR-1612, FR-341
  it("offers Release on the channel with a live send", () => {
    const sent = open(PhoneChannels, rig([red]));

    click("Release Red 2");

    expect(sent).toContainEqual({ type: "ReleaseChannel", universe: 1, channel: 2 });
  });

  // @req US-898, FR-1612
  it('names that button "LIVE" and, when the channel is also set by hand, "HAND"', () => {
    open(PhoneChannels, rig([red]));
    const live = button("Release Red 2");
    expect(text(live)).toBe("LIVE");
    expect(live.title).toBe("Sent live · Release");
    void unmount(must(mounted));
    document.body.innerHTML = "";

    open(PhoneChannels, rig([red], { by_hand: [red] }));

    const hand = button("Release Red 2");
    expect(text(hand)).toBe("HAND");
    expect(hand.title).toBe("Set by hand · Release");
  });
});
