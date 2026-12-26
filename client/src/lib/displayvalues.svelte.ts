// The live values of one display: says to the value watch what it needs and
// follows its reports (ADR-0120).
import type { Control } from "../protocol/Control";
import type { State } from "../protocol/State";
import type { ValuesQuery } from "../protocol/ValuesQuery";
import type { ValuesReport } from "../protocol/ValuesReport";
import { displayOf, type LightReading } from "./displays";
import { displayNeeds, levelsOf, readingOf } from "./displayvalues";
import { valueWatch } from "./valuewatch";

/** Call while a component is set up. */
// @req FR-909, FR-912
export function useDisplayValues(
  control: () => Control,
  show: () => State,
  open: () => number | null,
  send: (message: Parameters<Parameters<typeof valueWatch.need>[0]>[0]) => void,
): { light(fixture: number): LightReading | undefined; readonly levels: (number | undefined)[] } {
  let report = $state.raw<ValuesReport>();
  const query = $derived(JSON.stringify(displayNeeds(control(), show(), open() !== null)));
  $effect(() => valueWatch.listen((r) => (report = r)));
  $effect(() => valueWatch.need(send, JSON.parse(query) as ValuesQuery));
  const settings = $derived(displayOf(control()));
  const levels = $derived(levelsOf(report, settings.meters, settings.shown));
  return {
    light: (fixture) => readingOf(show(), report, fixture, settings.shown),
    get levels() {
      return levels;
    },
  };
}
