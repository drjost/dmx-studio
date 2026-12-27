// Signal flow By control: one card per control with the output channels it
// drives now or could drive (US-638, FR-1025 to FR-1030).
import { describe, expect, it } from "vitest";
import { controlCards, searchCards, type Card } from "../src/lib/bycontrol";
import { connectedSources, sendingSources } from "../src/lib/connection";
import type { FixtureFlow } from "../src/protocol/FixtureFlow";
import type { FlowSource } from "../src/protocol/FlowSource";
import type { State } from "../src/protocol/State";
import { channel, desk, flows, row, via } from "./fixtures/bycontrol";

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
  return card(controlCards(desk(), report), "Fader 1").outputs[0]!;
}

describe("cards of the view By control", () => {
  // @req US-638, FR-1025
  it("has a card per fader and scene that is connected to an output channel", () => {
    const cards = controlCards(desk(), flows());
    expect(cards.map((c) => [c.name, c.where])).toEqual([
      ["Fader 1", "fader · Live page 1"],
      ["Fader 9", "fader · Live page 1"],
      ["Warm", "scene · Session column Looks"],
    ]);
  });

  // @req US-638, FR-1025
  it("has a card per effect instance, also a stopped one", () => {
    const s = desk({
      effects: {
        instances: [
          { name: "Breathe", definition: "Sine", targets: [{ type: "Group", group: "Front" }] },
        ],
      },
    } as Partial<State>);
    const report = flows();
    report[0]!.channels[0]!.sources.push(row("Effect", "Breathe", "NotSending"));
    const breathe = card(controlCards(s, report), "Breathe");
    expect([breathe.kind, breathe.where]).toEqual(["effect", "effect instance · on Front"]);
    expect(statuses(breathe)).toEqual([["Wash 1 · Dimmer", false, "This control is not sending"]]);
  });

  // @req US-638, FR-1026
  it("lists every connected channel once with via, address, sends and output", () => {
    const one = card(controlCards(desk(), flows()), "Fader 1");
    expect(one.outputs.map((o) => [o.name, o.via, o.label, o.sends, o.value, o.meter])).toEqual([
      ["Wash 1 · Dimmer", "via Front · Intensity", "Ch 1 · U1 · 21", "80%", "204", 80],
      ["Wash 2 · Dimmer", "via Front · Intensity", "Ch 1 · U1 · 41", "80%", "242", 95],
      ["Wash 3 · Dimmer", "via Front · Intensity", "Ch 1 · U1 · 61", "80%", "51", 20],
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
    s.layouts[0]!.pages[0]!.controls.push({
      name: "Speed",
      kind: "Knob",
      x: 2,
      y: 1,
      w: 1,
      h: 1,
      behaviour: "Speed",
    });
    const report = flows();
    report[0]!.channels[0]!.sources.push(row("Effect", "Breathe", "Lower", 35));
    const speed = card(controlCards(s, report), "Speed");
    expect(statuses(speed)).toEqual([["Wash 1 · Dimmer", false, "Fader 1 is higher (80%)"]]);
  });

  // @req US-638, FR-1027
  it("says why a control drives or could drive each channel", () => {
    const cards = controlCards(desk(), flows());
    expect(statuses(card(cards, "Fader 1"))).toEqual([
      ["Wash 1 · Dimmer", true, "only source"],
      ["Wash 2 · Dimmer", false, "Fader 9 is higher (95%)"],
      ["Wash 3 · Dimmer", false, "Set by hand on this channel"],
    ]);
    expect(statuses(card(cards, "Fader 9"))).toEqual([
      ["Wash 2 · Dimmer", true, "highest of 2 sources"],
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
    report[0]!.channels[0]!.sources = [row("Scene", "Warm", "Counts", 80)];
    expect(statuses(card(controlCards(s, report), "Warm"))).toEqual([
      ["Wash 1 · Dimmer", true, "only source"],
    ]);
    report[0]!.channels[0]!.sources = [row("Scene", "Cold", "Counts", 80)];
    expect(statuses(card(controlCards(s, report), "Warm"))).toEqual([
      ["Wash 1 · Dimmer", false, "Cold changed later"],
    ]);
    expect(statuses(card(controlCards(desk(), report), "Warm"))).toEqual([
      ["Wash 1 · Dimmer", false, "This control is not sending"],
    ]);
  });

  // @req US-638, FR-1028
  it("gives all sources of an output in their order with the card's row marked", () => {
    const out = card(controlCards(desk(), flows()), "Fader 1").outputs[1]!;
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
        ["Fader 1", ["Wash 2 · Dimmer"]],
        ["Fader 9", ["Wash 2 · Dimmer"]],
      ]);
    }
    expect(found("xyz")).toEqual([]);
  });

  // @req US-638, FR-1030
  it("shows all outputs of a card whose control name matches", () => {
    expect(found("fader 1")).toEqual([
      ["Fader 1", ["Wash 1 · Dimmer", "Wash 2 · Dimmer", "Wash 3 · Dimmer"]],
    ]);
  });

  // @req US-638, FR-1030
  it("filters the rows and hides cards left without any", () => {
    expect(found("", "now")).toEqual([
      ["Fader 1", ["Wash 1 · Dimmer"]],
      ["Fader 9", ["Wash 2 · Dimmer"]],
    ]);
    expect(found("", "could").map(([name]) => name)).toEqual(["Fader 1", "Warm"]);
  });
});

describe("the report with every connected source", () => {
  // @req US-638, FR-1027, FR-1023
  it("keeps the sources that send nothing beside the filtered ones", () => {
    const sources = [row("Control", "A", "Counts"), row("Control", "B", "NotSending")];
    const report = sendingSources({
      query: { Fixtures: { fixtures: [1] } },
      fixtures: [{ fixture: 1, name: "Par", channels: [channel(sources)] }],
    });
    const found = report.fixtures[0]!.channels[0]!;
    expect(found.sources).toEqual([sources[0]]);
    expect(connectedSources(found)).toEqual(sources);
  });
});
