// Group faders are sources like Live faders: what the Channels view says about
// them (US-884, US-893; ADR-0185). The state keeps the group faders that send
// in `group_hand`.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import ChannelsScreen from "../src/screens/ChannelsScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { groupChannelText } from "../src/lib/channelsview";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { GroupChannelState } from "../src/protocol/GroupChannelState";
import type { State } from "../src/protocol/State";
import { forgetSearches } from "../src/lib/viewbar";
import { liveProps } from "./fixtures/props.svelte";
import { fixture, show } from "./fixtures/show";
import { all, button, click, must, text } from "./fixtures/dom";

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
