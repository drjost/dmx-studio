// The live colour of the stripe of one fader, for the wide and the phone
// card: says to the value watch what it needs and follows its reports.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { State } from "../protocol/State";
import type { ValuesQuery } from "../protocol/ValuesQuery";
import type { ValuesReport } from "../protocol/ValuesReport";
import { knobStripe, stripeQuery } from "./knobstripe";
import { valueWatch } from "./valuewatch";

/** Call while a component is set up; `colour` is undefined without a stripe. */
// @req FR-904, FR-1462, FR-1468
export function useStripe(
  control: () => Control,
  show: () => State,
  selection: () => number[],
  send: () => (message: ClientMessage) => void,
): { readonly colour: string | undefined } {
  let report = $state.raw<ValuesReport>();
  const query = $derived(JSON.stringify(stripeQuery(control(), show(), selection())));
  $effect(() => valueWatch.listen((r) => (report = r)));
  $effect(() => valueWatch.need(send(), JSON.parse(query) as ValuesQuery));
  const colour = $derived(knobStripe(control(), show(), selection(), report));
  return {
    get colour() {
      return colour;
    },
  };
}
