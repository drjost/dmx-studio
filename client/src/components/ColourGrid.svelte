<script lang="ts">
  // The cells of a Colour grid control: one button per colour, in the colour
  // its fixed values describe (US-660).
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Control } from "../protocol/Control";
  import type { State } from "../protocol/State";
  import { gridColours, gridPressMessages, gridShape, screenColour } from "../lib/colourgrid";
  import { labelOf } from "../lib/pages";

  let {
    control,
    show,
    selection,
    send,
    sent = $bindable(),
  }: {
    control: Control;
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    /** The colour sent last from this device (Q-590). */
    sent?: string | undefined;
  } = $props();

  const label = $derived(labelOf(control, show));
  const colours = $derived(gridColours(control));
  let width = $state(0);
  let height = $state(0);
  // @req FR-1164: until the box is measured, a page cell counts as 100 x 80.
  const shape = $derived(
    gridShape(colours.length, width || control.w * 100, height || control.h * 80),
  );
</script>

<div
  class="cells"
  bind:clientWidth={width}
  bind:clientHeight={height}
  style:--columns={shape.columns}
  style:--rows={shape.rows}
>
  {#each colours as c (c.name)}
    <button
      type="button"
      class={["cell", { lit: sent === c.name }]}
      style:background={screenColour(c)}
      title={c.name}
      aria-label={c.name}
      aria-pressed={sent === c.name}
      onclick={() => {
        // @req FR-1466
        if (control.muted) return;
        sent = c.name;
        for (const m of gridPressMessages(control, show, selection, c)) send(m);
      }}
    ></button>
  {:else}
    <small>{label}: no colours</small>
  {/each}
</div>

<style>
  small {
    font-size: var(--fs-label);
    font-weight: 500;
    color: var(--muted);
  }
  .cells {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
    gap: 4px;
  }
  .cell {
    min-width: 0;
    min-height: 0;
    padding: 0;
    border-radius: 8px;
    border: 1px solid var(--line-strong);
  }
  .cell.lit {
    border: 3px solid var(--white);
    box-shadow: 0 0 0 1px var(--black);
  }
</style>
