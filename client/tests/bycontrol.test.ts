// Signal flow By control: one card per control with the output channels it
// drives now or could drive (US-638, FR-1045 to FR-1030).
import { describe, expect, it } from "vitest";
import { controlCards, searchCards, type Card, type Output } from "../src/lib/bycontrol";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { FixtureFlow } from "../src/protocol/FixtureFlow";
import type { FlowSource } from "../src/protocol/FlowSource";
import type { State } from "../src/protocol/State";
import { channel, desk, flows, row, via } from "./fixtures/bycontrol";

/** The first channel of the report. */
const first = (flows: FixtureFlow[]) => flows.flatMap((f) => f.channels).at(0) as FlowChannel;

const card = (cards: Card[], name: string): Card => {
  const found = cards.find((c) => c.name === name);
  if (!found) throw new Error(`no card ${name}`);
  return found;
};
const statuses = (c: Card) => c.outputs.map((o) => [o.name, o.drives, o.reason]);

/** The one output of the card "Fader 1" for a channel with these sources. */
function only(sources: FlowSource[], rule: "Highest" | "Latest" | "Top" | "Lowest" | "Add") {
  const report: FixtureFlow[] = [
    { fixture: 1, name: "Wash 1", channels: [channel(sources, { mix_rule: rule })] },
  ];
  return card(controlCards(desk(), report), "Fader 1").outputs[0] as Output;
}

describe("cards of the view By control", () => {
  // @req US-638, FR-1045
  it("has a card per fader and scene that is connected to an output channel", () => {
    const cards = controlCards(desk(), flows());
    expect(cards.map((c) => [c.name, c.where])).toEqual([
      ["Fader 1", "fader · Live page 1"],
      ["Fader 9", "fader · Live page 1"],
      ["Warm", "scene · Session column Looks"],
    ]);
  });

  // @req US-638, FR-1045
  it("has a card per effect instance, also a stopped one", () => {
    const s = desk({
      effects: {
        instances: [
          { name: "Breathe", definition: "Sine", targets: [{ type: "Group", group: "Front" }] },
        ],
      },
    } as Partial<State>);
    const report = flows();
    first(report).sources.push(row("Effect", "Breathe", "NotSending"));
    const breathe = card(controlCards(s, report), "Breathe");
    expect([breathe.kind, breathe.where]).toEqual(["effect", "effect · on Front"]);
    expect(statuses(breathe)).toEqual([
      ["Wash 1 · Intensity", false, "This control is not sending"],
    ]);
  });

  // @req US-638, FR-1026
  it("lists every connected channel once with via, address, sends and output", () => {
    const one = card(controlCards(desk(), flows()), "Fader 1");
    expect(one.outputs.map((o) => [o.name, o.via, o.label, o.sends, o.value, o.meter])).toEqual([
      ["Wash 1 · Intensity", "via Front · Intensity", "Ch 1 · U1 · 21", "80%", "80%", 80],
      ["Wash 2 · Intensity", "via Front · Intensity", "Ch 1 · U1 · 41", "80%", "95%", 95],
      ["Wash 3 · Intensity", "via Front · Intensity", "Ch 1 · U1 · 61", "80%", "20%", 20],
    ]);
    const nine = card(controlCards(desk(), flows()), "Fader 9");
    expect(nine.outputs.map((o) => o.via)).toEqual(["direct"]);
  });

  // @req US-638, FR-1026
  it("lists the channels of the instance a fader feeds, with the state of the instance", () => {
    const s = desk({
      effects: {
        instances: [
          {
            name: "Breathe",
            definition: "Sine",
            targets: [{ type: "Group", group: "Front" }],
            inputs: { Speed: { from: "Control", control: "Speed" } },
          },
        ],
      },
    } as unknown as Partial<State>);
    s.layouts
      .flatMap((l) => l.pages)
      .at(0)
      ?.controls.push({
        name: "Speed",
        kind: "Knob",
        x: 2,
        y: 1,
        w: 1,
        h: 1,
        behaviour: "Speed",
      });
    const report = flows();
    first(report).sources.push(row("Effect", "Breathe", "Lower", 35));
    const speed = card(controlCards(s, report), "Speed");
    expect(statuses(speed)).toEqual([["Wash 1 · Intensity", false, "Fader 1 is higher (80%)"]]);
  });

  // @req US-638, FR-1026, FR-846
  it("lists the channels of the instance that a button feeds", () => {
    const s = desk({
      effects: {
        instances: [
          {
            name: "Breathe",
            definition: "Sine",
            targets: [{ type: "Group", group: "Front" }],
            inputs: { Gate: { from: "Control", control: "Hit" } },
          },
        ],
      },
    } as unknown as Partial<State>);
    s.layouts
      .flatMap((l) => l.pages)
      .at(0)
      ?.controls.push({ name: "Hit", kind: "Button", x: 2, y: 1, w: 1, h: 1, behaviour: "Flash" });
    const report = flows();
    first(report).sources.push(row("Effect", "Breathe", "NotSending"));
    const hit = card(controlCards(s, report), "Hit");
    expect(statuses(hit)).toEqual([["Wash 1 · Intensity", false, "This control is not sending"]]);
  });

  // @req US-638, FR-1027
  it("says why a control drives or could drive each channel", () => {
    const cards = controlCards(desk(), flows());
    expect(statuses(card(cards, "Fader 1"))).toEqual([
      ["Wash 1 · Intensity", true, "only source"],
      ["Wash 2 · Intensity", false, "Fader 9 is higher (95%)"],
      ["Wash 3 · Intensity", false, "Set by hand on this channel"],
    ]);
    expect(statuses(card(cards, "Fader 9"))).toEqual([
      ["Wash 2 · Intensity", true, "highest of 2 sources"],
    ]);
  });

  // @req US-638, FR-1027
  it("names the reason by the rule of the channel", () => {
    const winner = row("Control", "Fader 9", "Counts", 30);
    const mine = (state: NonNullable<FlowSource["state"]>) =>
      row("Control", "Fader 1", state, 80, via);
    expect(only([winner, mine("Older")], "Latest").reason).toBe("Fader 9 changed later");
    expect(only([winner, mine("Below")], "Top").reason).toBe("Fader 9 is above it");
    expect(only([winner, mine("Higher")], "Lowest").reason).toBe("Fader 9 is lower (30%)");
    const other = row("Control", "Fader 9", "Lower", 30);
    expect(only([mine("Counts"), other], "Latest").reason).toBe("changed last");
    expect(only([mine("Counts"), other], "Top").reason).toBe("top of 2 sources");
    expect(only([mine("Counts"), other], "Lowest").reason).toBe("lowest of 2 sources");
    expect(only([mine("Adds"), row("Control", "Fader 9", "Adds", 30)], "Add").reason).toBe(
      "added to 2 sources",
    );
    expect(only([mine("NotSending"), winner], "Highest").reason).toBe(
      "This control is not sending",
    );
  });

  // @req US-638, FR-1027
  it("counts the scene of the row Scenes for the card of that scene", () => {
    const s = desk({ current_scene: "Warm" });
    const report = flows();
    first(report).sources = [row("Scene", "Warm", "Counts", 80)];
    expect(statuses(card(controlCards(s, report), "Warm"))).toEqual([
      ["Wash 1 · Intensity", true, "only source"],
    ]);
    first(report).sources = [row("Scene", "Cold", "Counts", 80)];
    expect(statuses(card(controlCards(s, report), "Warm"))).toEqual([
      ["Wash 1 · Intensity", false, "Cold changed later"],
    ]);
    expect(statuses(card(controlCards(desk(), report), "Warm"))).toEqual([
      ["Wash 1 · Intensity", false, "This control is not sending"],
    ]);
  });

  // @req US-638, FR-1028
  it("gives all sources of an output in their order with the card's row marked", () => {
    const out = card(controlCards(desk(), flows()), "Fader 1").outputs[1] as Output;
    expect(out.rule).toBe("Highest wins");
    expect(out.sources.map((x) => [x.name, x.via, x.level, x.state, x.mine])).toEqual([
      ["Fader 9", "", "95%", "counts", false],
      ["Fader 1", "Front · Intensity", "80%", "lower", true],
    ]);
  });
});

describe("search and filter of the view By control", () => {
  const cards = controlCards(desk(), flows());
  const found = (query: string, filter: "all" | "now" | "could" = "all") =>
    searchCards(cards, query, filter).map((s) => [s.card.name, s.outputs.map((o) => o.name)]);

  // @req US-638, FR-1030
  it("keeps the cards with a matching output, showing only these outputs", () => {
    for (const query of ["41", "U1.41", "U1 41", "u1:41", "wash 2"]) {
      expect(found(query)).toEqual([
        ["Fader 1", ["Wash 2 · Intensity"]],
        ["Fader 9", ["Wash 2 · Intensity"]],
      ]);
    }
    expect(found("xyz")).toEqual([]);
  });

  // @req US-638, FR-1030
  it("shows all outputs of a card whose control name matches", () => {
    expect(found("fader 1")).toEqual([
      ["Fader 1", ["Wash 1 · Intensity", "Wash 2 · Intensity", "Wash 3 · Intensity"]],
    ]);
  });

  // @req US-638, FR-1030
  it("filters the rows and hides cards left without any", () => {
    expect(found("", "now")).toEqual([
      ["Fader 1", ["Wash 1 · Intensity"]],
      ["Fader 9", ["Wash 2 · Intensity"]],
    ]);
    expect(found("", "could").map(([name]) => name)).toEqual(["Fader 1", "Warm"]);
  });
});

/** The desk with the Live labels "Stage wash" for Fader 1 and "Key light" for Fader 9. */
function labelledDesk(): State {
  const s = desk();
  const labels: Record<string, string> = { "Fader 1": "Stage wash", "Fader 9": "Key light" };
  for (const c of s.layouts.flatMap((l) => l.pages).flatMap((p) => p.controls)) {
    const label = labels[c.name];
    if (label) c.label = label;
  }
  return s;
}

describe("reasons of the view By control with Live labels", () => {
  // @req US-638, FR-396, FR-1027
  it.each([
    ["Highest", "Lower", "Key light is higher (95%)"],
    ["Lowest", "Higher", "Key light is lower (95%)"],
    ["Top", "Below", "Key light is above it"],
    ["Latest", "Older", "Key light changed later"],
  ] as const)("names the other control by its label (%s wins)", (rule, state, reason) => {
    const sources = [row("Control", "Fader 9", "Counts", 95), row("Control", "Fader 1", state, 80)];
    const report: FixtureFlow[] = [
      { fixture: 1, name: "Wash 1", channels: [channel(sources, { mix_rule: rule })] },
    ];
    const one = card(controlCards(labelledDesk(), report), "Stage wash");
    expect(one.outputs[0]?.reason).toBe(reason);
  });
});
