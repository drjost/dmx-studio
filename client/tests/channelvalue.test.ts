import { describe, expect, it } from "vitest";
import { channelMark, channelSourceName } from "../src/lib/channelvalue";
import { behaviourOf, behavioursOf, levelMessages, levelOf } from "../src/lib/controls";
import { controlCards } from "../src/lib/bycontrol";
import { flowSourceChips } from "../src/lib/flowboard";
import { conflicts, matrixRows } from "../src/lib/linking";
import type { Control } from "../src/protocol/Control";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { Link } from "../src/protocol/Link";
import { layout, show } from "./fixtures/show";

const red: Link = { type: "Channel", universe: 1, channel: 2 };

const fader = (name: string, patch: Partial<Control> = {}): Control => ({
  name,
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  behaviour: "ChannelValue",
  targets: [red],
  ...patch,
});

const withFaders = (...controls: Control[]) =>
  show({
    layouts: [{ ...layout(), pages: [{ name: "One", controls }] }],
  });

const channel = (patch: Partial<FlowChannel> = {}): FlowChannel => ({
  attribute: "Red",
  rule: "Latest",
  sources: [
    {
      kind: "Control",
      name: "Channel value",
      group: null,
      channel: null,
      sent: 40,
      level: 40,
      counts: true,
    },
  ],
  processing: null,
  masters: [],
  level: 40,
  universe: 1,
  addresses: [2],
  dmx: [102],
  ...patch,
});

describe("the fader behaviour Channel value", () => {
  // @req US-413, FR-721
  it("is offered to a fader linked to one channel and sends the plain position", () => {
    const c = fader("A", { shape: { low: 50, high: 100, curve: "Linear", strength: 0, fan: 0 } });
    expect(behavioursOf(c)).toContain("ChannelValue");
    expect(behavioursOf(fader("A", { targets: [{ type: "Group", name: "Front" }] }))).not.toContain(
      "ChannelValue",
    );
    expect(behaviourOf(c)).toBe("ChannelValue");
    expect(levelMessages(c, show(), [], 30)).toEqual([
      { type: "SetChannelValue", target: red, level: 30 },
    ]);
  });

  // @req US-413, FR-722
  it("shows the shared value of its channel and a mark while another source wins", () => {
    const state = show({ channel_values: [{ target: red, level: 40, output: 80 }] });
    expect(levelOf(fader("A"), state, [])).toBe(40);
    expect(levelOf(fader("B"), state, [])).toBe(40);
    expect(channelMark(fader("B"), state)).toBe(80);
    expect(channelMark(fader("B"), show({ channel_values: [{ target: red, level: 40 }] }))).toBe(
      undefined,
    );
  });

  // @req US-413, FR-723
  it("is one input in Signal flow that names the faders, without a warning", () => {
    const state = withFaders(fader("A"), fader("B", { x: 2, label: "Red rear" }));
    const chips = flowSourceChips(channel(), null, (s) => channelSourceName(state, channel(), s));
    expect(chips.map((c) => c.name)).toEqual(["Channel value (A, Red rear)"]);
    const source = { kind: "Control", name: "Channel value", group: null, channel: null } as const;
    const idle = channel({
      sources: [{ ...source, sent: 0, level: 0, counts: false, state: "NotSending" }],
    });
    const cards = controlCards(state, [{ fixture: 1, name: "Par 1", channels: [idle] }]);
    expect(cards.map((c) => c.name)).toEqual(["A", "Red rear"]);
    expect(cards[0]?.outputs[0]?.sources.map((s) => s.name)).toEqual([
      "Channel value (A, Red rear)",
    ]);
    const matrix = matrixRows(state.layouts[0] ?? layout(), state, "all");
    expect(conflicts(matrix, 1)).toEqual([]);
  });
});
