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
    <form onsubmit={apply}>
      <strong>Channel {selected}</strong>
      <input
        type="range"
        min="0"
        max="255"
        bind:value
        oninput={() => send(setChannelMessage(universe, selected ?? 1, value))}
      />
      <input type="number" min="0" max="255" bind:value />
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
  .universe {
    display: inline-flex;
    gap: 0.5rem;
    align-items: center;
  }
  input,
  button {
    min-height: 44px;
    font-size: 1rem;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: center;
    margin: 0.5rem 0;
  }
  .grid {
    overflow-x: auto;
    font-variant-numeric: tabular-nums;
  }
  .row {
    display: flex;
    gap: 2px;
    margin-bottom: 2px;
  }
  .first {
    width: 2.5rem;
    min-width: 2.5rem;
    text-align: right;
    padding-right: 0.25rem;
    color: #888;
    align-self: center;
  }
  .cell {
    min-width: 44px;
    min-height: 44px;
    padding: 0;
    background: #222;
    color: #eee;
    border: 1px solid #333;
  }
  .cell.set {
    background: #a60;
  }
  .cell.selected {
    outline: 2px solid #4af;
  }
</style>
