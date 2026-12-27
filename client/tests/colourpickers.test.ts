import { describe, expect, it } from "vitest";
import { pickColourMessages, pickerHex, bands, type Band } from "../src/lib/channelsview";
import { channelSourceName } from "../src/lib/channelvalue";
import { pickerMessages } from "../src/lib/controls";
import { controlCards } from "../src/lib/bycontrol";
import {
  groupColourMessages,
  groupColourOf,
  hasGroupColour,
  hueSaturation,
  remoteColour,
} from "../src/lib/groupcolour";
import { reaches } from "../src/lib/linking";
import { buildTree, tabCounts } from "../src/lib/targetpicker";
import type { Control } from "../src/protocol/Control";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { GroupChannelState } from "../src/protocol/GroupChannelState";
import type { State } from "../src/protocol/State";
import { fixture, layout, show } from "./fixtures/show";

const rgb = { red: 100, green: 0, blue: 0 };

const channel = (name: "Red" | "Green" | "Blue" | "Intensity"): GroupChannelState => ({
  name,
  kind: "Automatic",
  changed: false,
  attribute: name,
  routes: [2, 1].map((id) => ({ fixture: id, attribute: name, scale: 100, invert: false })),
  processing: { limit: 100, curve: "Linear", strength: 100, smooth_ms: 0 },
});

const withColour = (patch: Partial<State> = {}): State =>
  show({
    group_channels: [
      {
        group: "Pars",
        channels: [channel("Intensity"), channel("Red"), channel("Green"), channel("Blue")],
        offered: [],
      },
    ],
    ...patch,
  });

const picker: Control = {
  name: "Wheel",
  kind: "ColourPicker",
  x: 1,
  y: 1,
  w: 2,
  h: 2,
  targets: [{ type: "GroupChannel", group: "Pars", channel: "Colour" }],
};

const withPicker = (patch: Partial<State> = {}) =>
  withColour({
    layouts: [{ ...layout(), pages: [{ name: "One", controls: [picker] }] }],
    ...patch,
  });

describe("the swatch of a fixture in the Channels view", () => {
  // @req US-422, FR-724
  it("sets red, green and blue of the fixture by hand and nothing else", () => {
    // Par 2 has a white channel at address 9, which stays as it is.
    expect(pickColourMessages(show(), [2], [], rgb)).toEqual([
      { type: "SetChannel", universe: 1, channel: 6, value: 255 },
      { type: "SetChannel", universe: 1, channel: 7, value: 0 },
      { type: "SetChannel", universe: 1, channel: 8, value: 0 },
    ]);
  });

  // @req US-422, FR-724
  it("also sets the other selected fixtures only if the fixture is selected", () => {
    const channels = (m: ReturnType<typeof pickColourMessages>) =>
      m.flatMap((x) => (x.type === "SetChannel" ? [x.channel] : []));
    expect(channels(pickColourMessages(show(), [1], [1, 2, 3], rgb))).toEqual([2, 3, 4, 6, 7, 8]);
    expect(channels(pickColourMessages(show(), [1], [2], rgb))).toEqual([2, 3, 4]);
  });

  // @req US-422, FR-724
  it("opens the picker on the colour of the channels, white where they are dark", () => {
    const [band] = bands(show(), 1, true);
    const values = new Array<number>(512).fill(0);
    expect(pickerHex(band as Band, values)).toBe("#ffffff");
    values[1] = 255;
    expect(pickerHex(band as Band, values)).toBe("#ff0000");
  });
});

describe("the group channel Colour", () => {
  // @req US-422, FR-725
  it("exists where all fixtures of the group have red, green and blue", () => {
    expect(hasGroupColour(withColour(), "Pars")).toBe(true);
    const some = withColour({
      group_channels: [{ group: "Pars", channels: [channel("Red")], offered: [] }],
    });
    expect(hasGroupColour(some, "Pars")).toBe(false);
  });

  // @req US-422, FR-725
  it("shows the current colour of the fixtures, values set by hand in DMX included", () => {
    const lit = withColour({
      fixtures: [
        fixture(1, "Par 1", ["Intensity", "Red", "Green", "Blue"], 1, { Red: 100 }),
        fixture(2, "Par 2", ["Intensity", "Red", "Green", "Blue", "White"], 5, { Red: 100 }),
      ],
    });
    expect(groupColourOf(lit, "Pars")).toEqual({ red: 100, green: 0, blue: 0 });
    const values = new Array<number>(512).fill(0);
    values[3] = 255;
    values[7] = 255;
    const hand = withColour({
      universes: [{ universe: 1, route: null, values, set_channels: [4, 8] }],
    });
    expect(groupColourOf(hand, "Pars")).toEqual({ red: 0, green: 0, blue: 100 });
  });

  // @req US-422, FR-725
  it("sets the three group channels as moving them would", () => {
    expect(groupColourMessages("Pars", { red: 100, green: 50, blue: 0 })).toEqual(
      [
        ["Red", 100],
        ["Green", 50],
        ["Blue", 0],
      ].map(([name, level]) => ({
        type: "SetGroupChannelByHand",
        group: "Pars",
        channel: name,
        level,
      })),
    );
  });
});

describe("the colour picker as a remote of a group colour", () => {
  // @req US-422, FR-726
  it("sends channel values for red, green and blue only, not for the selection", () => {
    expect(pickerMessages(picker, withColour(), [1], 0, 100)).toEqual(
      [
        ["Red", 100],
        ["Green", 0],
        ["Blue", 0],
      ].map(([name, level]) => ({
        type: "SetChannelValue",
        target: { type: "GroupChannel", group: "Pars", channel: name },
        level,
      })),
    );
  });

  // @req US-422, FR-726
  it("follows the colour of the group", () => {
    const state = withColour({
      universes: [],
      fixtures: [
        fixture(1, "Par 1", ["Intensity", "Red", "Green", "Blue"], 1, { Green: 100 }),
        fixture(2, "Par 2", ["Intensity", "Red", "Green", "Blue"], 5, { Green: 100 }),
      ],
    });
    expect(remoteColour(picker, state)).toEqual({ red: 0, green: 100, blue: 0 });
    expect(hueSaturation({ red: 0, green: 100, blue: 0 })).toEqual({ hue: 120, saturation: 100 });
    expect(hueSaturation({ red: 0, green: 0, blue: 0 })).toEqual({ hue: 0, saturation: 0 });
    expect(remoteColour({ ...picker, targets: [] }, state)).toBeUndefined();
  });

  // @req US-422, FR-726
  it("is offered to colour pickers only", () => {
    const names = (colour: boolean) =>
      JSON.stringify(buildTree(withColour(), colour)).includes("Pars · Colour");
    expect(names(true)).toBe(true);
    expect(names(false)).toBe(false);
    expect(tabCounts(withColour(), true)["Group channels"]).toBe(5);
    expect(tabCounts(withColour())["Group channels"]).toBe(4);
  });

  // @req US-422, FR-726
  it("reaches the red, green and blue channels of the group", () => {
    const got = reaches(picker, withColour(), [3]);
    expect(got.map((r) => r.fixture.id)).toEqual([2, 1]);
    expect(got[1]?.channels.map((c) => c.function)).toEqual(["Red", "Green", "Blue"]);
  });

  // @req US-422, FR-726
  it("is named as part of the input Channel value in Signal flow", () => {
    const red: FlowChannel = {
      attribute: "Red",
      rule: "Latest",
      sources: [],
      processing: null,
      masters: [],
      level: null,
      universe: 1,
      addresses: [2],
      dmx: [0],
    };
    const source = { name: "Channel value", group: "Pars", channel: "Red" };
    expect(channelSourceName(withPicker(), red, source)).toBe("Channel value (Wheel)");
    const idle = { ...source, kind: "Control", sent: 0, level: 0, counts: false } as const;
    const report = { ...red, sources: [{ ...idle, state: "NotSending" as const }] };
    const [card] = controlCards(withPicker(), [{ fixture: 1, name: "Par 1", channels: [report] }]);
    expect(card?.name).toBe("Wheel");
    expect(card?.outputs[0]?.sources.map((s) => [s.name, s.state])).toEqual([
      ["Channel value (Wheel)", "not sending"],
    ]);
  });
});
