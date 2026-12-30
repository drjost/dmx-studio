// What the displays ask the one value watch for and read from its reports
// (ADR-0120). Free of the DOM, so that it can be tested.
import type { ChannelSource } from "../protocol/ChannelSource";
import type { Control } from "../protocol/Control";
import type { FixtureState } from "../protocol/FixtureState";
import type { MeterSource } from "../protocol/MeterSource";
import type { State } from "../protocol/State";
import type { ValueShown } from "../protocol/ValueShown";
import type { ValuesQuery } from "../protocol/ValuesQuery";
import type { ValuesReport } from "../protocol/ValuesReport";
import { shownNameOf } from "./controlname";
import { displayOf, tilesOf, type LightReading } from "./displays";
import { fixtureLight } from "./stageplan";

/** What the server has to report for this display; `sources` while a tile is open. */
// @req FR-909, FR-910, FR-912
export function displayNeeds(control: Control, show: State, sources: boolean): ValuesQuery {
  const settings = displayOf(control);
  if (control.kind === "FixtureColours" || control.kind === "FixturePlan") {
    return { fixtures: tilesOf(show, settings.group).map((t) => t.fixture), sources };
  }
  if (control.kind !== "LevelMeter") return {};
  const query: Required<Pick<ValuesQuery, "channels" | "group_channels" | "outputs">> = {
    channels: [],
    group_channels: [],
    outputs: [],
  };
  for (const m of settings.meters) {
    if (m.type === "Channel") query.channels.push({ universe: m.universe, channel: m.channel });
    else if (m.type === "GroupChannel") {
      query.group_channels.push({ group: m.group, channel: m.channel });
    } else query.outputs.push({ instance: m.instance, output: m.output });
  }
  return query;
}

/** The source that gives the colour, as the Channels view names it (FR-338). */
// @req FR-396, FR-910
function colourSource(show: State, fixture: FixtureState, sources: ChannelSource[]): string | null {
  for (const attribute of ["Red", "Green", "Blue", "ColorWheel", "Intensity"] as const) {
    const offset = fixture.channels.indexOf(attribute);
    const found = sources.find((s) => offset >= 0 && s.address === fixture.address + offset);
    if (!found) continue;
    if (found.kind === "ByHand") return found.group ?? "By hand";
    // @req FR-1584
    if (found.kind === "GroupFader") return `${found.group} › ${found.channel}`;
    if (found.kind === "Control") return shownNameOf(show, found.name);
    return found.kind === "Effect" ? `effect ${found.name}` : found.name;
  }
  return null;
}

/** The light and values of one fixture as the display shows them (FR-900, FR-901). */
// @req FR-901, FR-909, FR-910
export function readingOf(
  show: State,
  report: ValuesReport | undefined,
  id: number,
  shown: ValueShown,
): LightReading | undefined {
  const fixture = show.fixtures.find((f) => f.id === id);
  const found = report?.fixtures.find((f) => f.fixture === id);
  if (!fixture || !found) return undefined;
  const values = shown === "Output" ? found.output : found.before;
  const value = (attribute: FixtureState["channels"][number]) => {
    const offset = fixture.channels.indexOf(attribute);
    return offset < 0 ? undefined : (values[offset] ?? 0);
  };
  return {
    ...fixtureLight(show, fixture, values),
    red: value("Red"),
    green: value("Green"),
    blue: value("Blue"),
    dimmer: value("Intensity"),
    source: colourSource(show, fixture, found.sources),
  };
}

/** The value of each bar in percent; undefined while the server has not reported it. */
// @req FR-901, FR-912
export function levelsOf(
  report: ValuesReport | undefined,
  meters: MeterSource[],
  shown: ValueShown,
): (number | undefined)[] {
  const percent = (found: { before: number; output: number } | undefined) =>
    found && ((shown === "Output" ? found.output : found.before) / 255) * 100;
  return meters.map((m) => {
    switch (m.type) {
      case "Channel":
        return percent(
          report?.channels.find((c) => c.universe === m.universe && c.channel === m.channel),
        );
      case "GroupChannel":
        return percent(
          report?.group_channels.find((c) => c.group === m.group && c.channel === m.channel),
        );
      // Masters act on fixture channels only (FR-901).
      case "Output":
        return report?.outputs.find((o) => o.instance === m.instance && o.output === m.output)
          ?.level;
    }
  });
}
