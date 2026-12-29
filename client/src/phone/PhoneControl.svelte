<script lang="ts">
  // One control card of a page on the phone (board Phone, FR-504): the same
  // card as on the wide layout (FR-1459).
  import LiveControl from "../components/LiveControl.svelte";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Control } from "../protocol/Control";
  import type { State } from "../protocol/State";

  let {
    control,
    show,
    selection,
    send,
  }: {
    control: Control;
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
  } = $props();
</script>

<!-- @req FR-504, FR-1072, FR-1459 -->
<LiveControl {control} {show} {selection} {send} phone />
