<script lang="ts">
  // The stage plan (US-020): fixtures placed by drag on a grid, each showing
  // the colour and intensity of the computed output, output on or off.
  import type { State } from "./protocol/State";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FixtureId } from "./protocol/FixtureId";
  import { placeMessage, planFixtures, removeMessage, snap, unplaced } from "./lib/stageplan";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();

  const COLUMNS = 16;
  const ROWS = 9;

  let plan: HTMLDivElement | undefined = $state();
  let dragging: FixtureId | undefined = $state();
  let chosen: FixtureId | undefined = $state();

  // @req FR-034, FR-035
  const placed = $derived(planFixtures(show, show.placements ?? []));
  const waiting = $derived(unplaced(show));

  function placeAt(fixture: FixtureId, clientX: number, clientY: number) {
    if (!plan) return;
    const box = plan.getBoundingClientRect();
    const spot = snap(
      (clientX - box.left) / box.width,
      (clientY - box.top) / box.height,
      COLUMNS,
      ROWS,
    );
    send(placeMessage(fixture, spot.x, spot.y));
  }

  function dragStart(event: DragEvent, fixture: FixtureId) {
    dragging = fixture;
    event.dataTransfer?.setData("text/plain", String(fixture));
  }

  function drop(event: DragEvent) {
    event.preventDefault();
    if (dragging !== undefined) placeAt(dragging, event.clientX, event.clientY);
    dragging = undefined;
  }

  // Touch and pointers without drag and drop: choose a fixture, then tap a cell.
  function tap(event: MouseEvent) {
    if (chosen === undefined) return;
    placeAt(chosen, event.clientX, event.clientY);
    chosen = undefined;
  }

  function choose(fixture: FixtureId) {
    chosen = chosen === fixture ? undefined : fixture;
  }
</script>

<section>
  <h2>Stage plan</h2>
  {#if !show.output_enabled}
    <p class="hint">DMX output is off: the plan shows the values without sending them.</p>
  {/if}

  <!-- Placing works with a pointer; keyboard users choose a fixture and use the list. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <div
    class="plan"
    role="application"
    aria-label="Stage plan, {COLUMNS} by {ROWS} cells; the audience is at the bottom"
    style:--columns={COLUMNS}
    style:--rows={ROWS}
    bind:this={plan}
    ondragover={(e) => e.preventDefault()}
    ondrop={drop}
    onclick={tap}
  >
    {#each placed as f (f.fixture)}
      <button
        type="button"
        class={{ lamp: true, chosen: chosen === f.fixture }}
        draggable="true"
        style:left="clamp(32px, {f.x * 100}%, calc(100% - 32px))"
        style:top="clamp(26px, {f.y * 100}%, calc(100% - 26px))"
        style:--light={f.colour}
        style:--level={f.intensity}
        title="{f.name}: {Math.round(f.intensity * 100)}%"
        aria-label="{f.name}, {Math.round(f.intensity * 100)}%"
        ondragstart={(e) => dragStart(e, f.fixture)}
        onclick={(e) => {
          e.stopPropagation();
          choose(f.fixture);
        }}
      >
        <span class="beam" aria-hidden="true"></span>
        <span class="label">{f.name}</span>
      </button>
    {/each}
  </div>

  {#if chosen !== undefined}
    <div class="actions">
      <span>Press a cell to move the fixture.</span>
      <button type="button" onclick={() => chosen !== undefined && send(removeMessage(chosen))}>
        Take off the plan
      </button>
      <button type="button" onclick={() => (chosen = undefined)}>Cancel</button>
    </div>
  {/if}

  {#if waiting.length > 0}
    <h3>Not on the plan</h3>
    <ul class="waiting">
      {#each waiting as f (f.id)}
        <li>
          <button
            type="button"
            draggable="true"
            class={{ chosen: chosen === f.id }}
            aria-pressed={chosen === f.id}
            ondragstart={(e) => dragStart(e, f.id)}
            onclick={() => choose(f.id)}
          >
            {f.name}
          </button>
        </li>
      {/each}
    </ul>
  {:else if show.fixtures.length === 0}
    <p class="hint">No fixtures yet. Add them with “+ Add fixtures”.</p>
  {/if}
</section>

<style>
  .hint {
    color: var(--muted);
    font-size: 13px;
    margin: 0 0 0.5rem;
  }
  .plan {
    position: relative;
    aspect-ratio: 16 / 9;
    max-height: 60vh;
    background-color: var(--plan-bg);
    background-image:
      linear-gradient(var(--plan-grid) 1px, transparent 1px),
      linear-gradient(90deg, var(--plan-grid) 1px, transparent 1px);
    background-size: calc(100% / var(--columns)) calc(100% / var(--rows));
    border: 1px solid var(--plan-line);
    border-bottom: 3px solid var(--plan-line);
    border-radius: 10px;
    overflow: hidden;
    touch-action: manipulation;
  }
  .lamp {
    position: absolute;
    transform: translate(-50%, -50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    min-width: 44px;
    min-height: 44px;
    padding: 2px;
    background: transparent;
    border: none;
    cursor: grab;
  }
  .beam {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 2px solid var(--plan-line);
    background: var(--light);
    opacity: calc(0.15 + 0.85 * var(--level));
    box-shadow: 0 0 calc(24px * var(--level)) calc(6px * var(--level)) var(--light);
  }
  .label {
    font-size: 11px;
    color: var(--text);
    white-space: nowrap;
  }
  .lamp.chosen .beam,
  .waiting button.chosen {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: center;
    margin: 0.5rem 0;
  }
  .actions button,
  .waiting button {
    min-height: 44px;
  }
  h3 {
    font-size: 13px;
    color: var(--muted);
    margin: 0.75rem 0 0.25rem;
  }
  .waiting {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    list-style: none;
    padding: 0;
    margin: 0;
  }
  .waiting button {
    cursor: grab;
  }
</style>
