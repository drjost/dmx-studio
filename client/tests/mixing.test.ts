import { describe, expect, it } from "vitest";
import {
  addressLabel,
  channelKindLabel,
  fixtureDarkness,
  flowSources,
  groupChannelFaderMessage,
  groupDarkness,
  groupMaster,
  groupMasterMessage,
  isMuted,
  isSoloed,
  masterLabel,
  muteMessage,
  offeredLabel,
  processingLabel,
  propertyMessage,
  routedLabel,
  ruleLabel,
  soloMessage,
  sourceLabel,
  watchMessage,
} from "../src/lib/mixing";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { FlowSource } from "../src/protocol/FlowSource";
import type { GroupChannelState } from "../src/protocol/GroupChannelState";
import type { State } from "../src/protocol/State";

/** Fixtures 1 and 2 in "Front", 3 and 4 in "Back", 5 in no group. */
function show(mute_solo: State["mute_solo"] = { muted: [], soloed: [] }): State {
  return {
    fixture_types: [],
    fixtures: [],
    universes: [],
    scenes: [],
    groups: [
      { name: "Front", fixtures: [1, 2], master: 70 },
      { name: "Back", fixtures: [3, 4] },
    ],
    palettes: [],
    fallback: null,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
    hang_output: "Hold",
    output_enabled: true,
    blackout: false,
    frozen: false,
    located: [],
    layouts: [
      {
        name: "Tablet",
        columns: 8,
        rows: 6,
        pages: [
          {
            name: "Show",
            controls: [
              {
                name: "Front fader",
                kind: "Fader",
                x: 1,
                y: 1,
                w: 1,
                h: 4,
                link: { type: "Attribute", attribute: "Intensity", group: "Front" },
              },
              { name: "Label", kind: "Button", x: 2, y: 1, w: 1, h: 1 },
            ],
          },
        ],
      },
    ],
    grand_master: 100,
    animations: [
      {
        name: "Chase",
        target: { Group: "Front" },
        pattern: { type: "Shape", shape: "Sine", attribute: "Intensity" },
        size: 100,
        cycle: { secs: 2, nanos: 0 },
        offset: 0,
        spread: "Forward",
        layer: "Absolute",
        fade_in: { secs: 0, nanos: 0 },
        fade_out: { secs: 0, nanos: 0 },
      },
    ],
    mute_solo,
  };
}

describe("mute, solo and group master", () => {
  // @req US-116, FR-366, FR-367
  it("builds the mute and solo messages for groups and fixtures", () => {
    expect(muteMessage({ kind: "Group", name: "Front" }, true)).toEqual({
      type: "SetMute",
      target: { kind: "Group", name: "Front" },
      on: true,
    });
    expect(soloMessage({ kind: "Fixture", id: 5 }, false)).toEqual({
      type: "SetSolo",
      target: { kind: "Fixture", id: 5 },
      on: false,
    });
  });

  // @req US-116, FR-366, FR-367
  it("tells whether a group or a fixture is muted or soloed", () => {
    const state = show({
      muted: [{ kind: "Group", name: "Back" }],
      soloed: [{ kind: "Fixture", id: 1 }],
    });

    expect(isMuted(state, { kind: "Group", name: "Back" })).toBe(true);
    expect(isMuted(state, { kind: "Group", name: "Front" })).toBe(false);
    expect(isSoloed(state, { kind: "Fixture", id: 1 })).toBe(true);
    expect(isSoloed(show(), { kind: "Fixture", id: 1 })).toBe(false);
  });

  // @req US-116, FR-370, FR-368
  it("marks fixtures and groups that give no light as muted or not soloed", () => {
    const state = show({
      muted: [{ kind: "Fixture", id: 2 }],
      soloed: [{ kind: "Group", name: "Front" }],
    });

    expect(fixtureDarkness(state, 1)).toBeNull();
    expect(fixtureDarkness(state, 2)).toBe("muted");
    expect(fixtureDarkness(state, 3)).toBe("not soloed");
    expect(fixtureDarkness(state, 5)).toBe("not soloed");
    expect(groupDarkness(state, "Front")).toBeNull();
    expect(groupDarkness(state, "Back")).toBe("not soloed");
    expect(fixtureDarkness(show(), 3)).toBeNull();
    expect(
      groupDarkness(show({ muted: [{ kind: "Group", name: "Back" }], soloed: [] }), "Back"),
    ).toBe("muted");
  });

  // @req US-118, FR-541
  it("reads and sets the group master, full when none was set", () => {
    expect(groupMaster(show(), "Front")).toBe(70);
    expect(groupMaster(show(), "Back")).toBe(100);
    expect(groupMasterMessage("Back", 40)).toEqual({
      type: "SetGroupMaster",
      group: "Back",
      level: 40,
    });
  });
});

describe("set by hand", () => {
  // @req US-119, FR-535
  it("sets a value of a single fixture in the property panel by hand", () => {
    expect(propertyMessage([3], "Red", 40)).toEqual({
      type: "SetByHand",
      fixtures: [3],
      attribute: "Red",
      level: 40,
    });
    expect(propertyMessage([3, 4], "Red", 40)).toEqual({
      type: "Set",
      fixtures: [3, 4],
      attribute: "Red",
      level: 40,
    });
  });

  // @req US-119, FR-379
  it("sets a group channel by hand from its fader in the channel view", () => {
    expect(groupChannelFaderMessage("Front", "Intensity", 60)).toEqual({
      type: "SetGroupChannelByHand",
      group: "Front",
      channel: "Intensity",
      level: 60,
    });
    expect(groupChannelFaderMessage("Front", "Intensity", null)).toEqual({
      type: "ReleaseGroupChannel",
      group: "Front",
      channel: "Intensity",
    });
  });
});

describe("group channels", () => {
  const channel = (kind: GroupChannelState["kind"], changed: boolean): GroupChannelState => ({
    name: "Red",
    kind,
    changed,
    attribute: "Red",
    routes: [
      { fixture: 1, attribute: "Red", scale: 100, invert: false },
      { fixture: 2, attribute: null, scale: 100, invert: false },
    ],
    processing: { limit: 100, curve: "Linear", strength: 100, smooth_ms: 0 },
  });

  // @req US-113, FR-356
  it("names the kind of a group channel and how many fixtures it drives", () => {
    expect(channelKindLabel(channel("Automatic", false))).toBe("automatic");
    expect(channelKindLabel(channel("Added", false))).toBe("added");
    expect(channelKindLabel(channel("Own", false))).toBe("own");
    expect(channelKindLabel(channel("Automatic", true))).toBe("changed");
    expect(routedLabel(channel("Automatic", false))).toBe("1 of 2");
  });

  // @req US-113, FR-352
  it("offers an attribute of only some fixtures with its count", () => {
    expect(offeredLabel({ attribute: "White", fixtures: 2, of: 4 })).toBe("White · 2 of 4");
  });

  // @req US-115, FR-543
  it("shows limit, curve and smooth as one processing step", () => {
    expect(processingLabel({ limit: 100, curve: "Linear", strength: 100, smooth_ms: 0 })).toBe("");
    expect(processingLabel({ limit: 75, curve: "Square", strength: 50, smooth_ms: 500 })).toBe(
      "Limit 75 % · Curve square 50 % · Smooth 0.5 s",
    );
  });
});

describe("signal flow", () => {
  const source = (over: Partial<FlowSource>): FlowSource => ({
    kind: "Control",
    name: "Front fader",
    group: null,
    channel: null,
    sent: 100,
    level: 80,
    counts: true,
    ...over,
  });

  // @req US-121, FR-375
  it("names the rule that decides a channel", () => {
    expect(ruleLabel("ByHand")).toBe("set by hand");
    expect(ruleLabel("Highest")).toBe("highest value");
    expect(ruleLabel("Latest")).toBe("latest change");
    expect(ruleLabel("OneSource")).toBe("one source");
    expect(ruleLabel("Nothing")).toBe("nothing sends");
  });

  // @req US-121, FR-374
  it("describes a source with its group channel and level", () => {
    expect(sourceLabel(source({ group: "Front", channel: "Intensity" }))).toBe(
      "Front fader via Front › Intensity · 80 %",
    );
    expect(sourceLabel(source({ kind: "Scene", name: "Look", level: 42.4 }))).toBe(
      "Scene Look · 42 %",
    );
    expect(sourceLabel(source({ kind: "ByHand", name: "" }))).toBe("Set by hand · 80 %");
  });

  // @req US-121, FR-376
  it("names the masters with their percentages", () => {
    expect(masterLabel({ kind: "Muted" })).toBe("muted");
    expect(masterLabel({ kind: "NotSoloed" })).toBe("not soloed");
    expect(masterLabel({ kind: "Solo" })).toBe("solo");
    expect(masterLabel({ kind: "GroupMaster", group: "Front", percent: 70 })).toBe(
      "group master Front 70 %",
    );
    expect(masterLabel({ kind: "GrandMaster", percent: 90 })).toBe("grand master 90 %");
    expect(masterLabel({ kind: "Blackout" })).toBe("blackout");
  });

  // @req US-121, FR-377
  it("shows the universe and both addresses of a 16-bit channel", () => {
    const pan: FlowChannel = {
      attribute: "Pan",
      rule: "OneSource",
      sources: [],
      processing: null,
      modifiers: [],
      masters: [],
      level: 50,
      universe: 2,
      addresses: [11, 12],
      dmx: [128, 0],
    };

    expect(addressLabel(pan)).toBe("U2 · 11/12");
  });

  // @req US-122, FR-378
  it("offers the controls with a link and the running animations to pick", () => {
    expect(flowSources(show())).toEqual([
      { kind: "control", name: "Front fader" },
      { kind: "animation", name: "Chase" },
    ]);
  });

  // @req US-121, US-122, FR-374, FR-378
  it("asks the server to watch fixtures or a source, or to stop", () => {
    expect(watchMessage({ Fixtures: { fixtures: [1] } })).toEqual({
      type: "WatchFlow",
      query: { Fixtures: { fixtures: [1] } },
    });
    expect(watchMessage(null)).toEqual({ type: "WatchFlow", query: null });
  });
});
