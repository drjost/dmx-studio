<script lang="ts">
  import type { State } from "./protocol/State";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import { releaseChannelMessage, rows, setChannelMessage } from "./lib/channels";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();

  let universe = $state(1);
  let selected: number | undefined = $state();
  let value = $state(0);

  const current = $derived(show.universes.find((u) => u.universe === universe));
  const values = $derived(current?.values ?? new Array<number>(512).fill(0));
  const setChannels = $derived(current?.set_channels ?? []);

  function choose(channel: number) {
    selected = channel;
    value = values[channel - 1] ?? 0;
  }

  function apply(event: SubmitEvent) {
    event.preventDefault();
    if (selected !== undefined) send(setChannelMessage(universe, selected, value));
  }

  function release() {
    if (selected !== undefined) send(releaseChannelMessage(universe, selected));
  }
</script>

<section>
  <h2>Channels</h2>
  <label class="universe">
    Universe
    <input type="number" min="1" bind:value={universe} />
  </label>

  {#if selected !== undefined}
    <form class="editor" onsubmit={apply}>
      <strong>Channel {selected}</strong>
      <input
        type="range"
        min="0"
        max="255"
        class="slider"
        bind:value
        oninput={() => send(setChannelMessage(universe, selected ?? 1, value))}
      />
      <input type="number" min="0" max="255" class="number" bind:value />
      <button type="submit">Set</button>
      <button type="button" onclick={release} disabled={!setChannels.includes(selected)}>
        Release
      </button>
      <button type="button" onclick={() => (selected = undefined)}>Close</button>
    </form>
  {/if}

  <div class="grid" role="grid" aria-label="Channels of universe {universe}">
    {#each rows(values, 16) as row (row.first)}
      <div class="row" role="row">
        <span class="first">{row.first}</span>
        {#each row.values as cell (cell.channel)}
          <button
            type="button"
            role="gridcell"
            class={{
              cell: true,
              set: setChannels.includes(cell.channel),
              selected: cell.channel === selected,
            }}
            title="Channel {cell.channel}"
            onclick={() => choose(cell.channel)}
          >
            {cell.value}
          </button>
        {/each}
      </div>
    {/each}
  </div>
</section>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .universe {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }
  .universe input {
    width: 5rem;
  }
  .editor {
    align-items: center;
    margin: var(--gap) 0;
    padding: 6px 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .slider {
    flex: 1 1 8rem;
  }
  .number {
    width: 4.5rem;
  }
  .grid {
    margin-top: var(--gap);
    overflow-x: auto;
    font-variant-numeric: tabular-nums;
  }
  .row {
    display: flex;
    gap: 2px;
    margin-bottom: 2px;
  }
  .first {
    width: 2.25rem;
    min-width: 2.25rem;
    text-align: right;
    padding-right: 4px;
    font-size: var(--fs-label);
    color: var(--muted);
    align-self: center;
  }
  .cell {
    min-width: var(--control-h);
    height: var(--control-h);
    padding: 0;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 3px;
    font-size: var(--fs-label);
    color: var(--text);
  }
  .cell.set {
    background: var(--accent-bg);
    border-color: var(--accent);
    color: var(--accent);
  }
  .cell.selected {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  /* @req NFR-020: grid cells sit close together, so they are full size on touch. */
  @media (pointer: coarse) {
    .cell {
      min-width: var(--touch);
      height: var(--touch);
    }
  }
</style>
