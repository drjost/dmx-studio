<script lang="ts">
  import { BLACK_HEX } from "../lib/palettes";
  // One display of a page (FR-906 to FR-914): it shows what the lights send
  // and sets nothing, whatever is tapped or dragged on it (FR-907).
  import { getContext } from "svelte";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { Control } from "../protocol/Control";
  import type { State } from "../protocol/State";
  import {
    displayOf,
    displayLabel,
    meterBars,
    planOf,
    tileColumns,
    tileDetails,
    tilesOf,
    toggleTile,
    type LightReading,
    type Tile,
  } from "../lib/displays";
  import { useDisplayValues } from "../lib/displayvalues.svelte";
  import { OPEN_VIEW, WINDOW_LAYOUT, type OpenView, type WindowLayout } from "../screens/context";
  import PhoneSheet from "../phone/PhoneSheet.svelte";
  import StatusDisplay from "./StatusDisplay.svelte";

  let {
    control,
    show,
    send,
    phone = false,
    framed = true,
  }: {
    control: Control;
    show: State;
    /** Only for the watch of live values; a display sets nothing (FR-907). */
    send: (message: ClientMessage) => void;
    phone?: boolean;
    /** With its own title and frame; a card of a page brings them (FR-1430). */
    framed?: boolean;
  } = $props();

  const open = getContext<OpenView | undefined>(OPEN_VIEW);
  const windowLayout = getContext<WindowLayout | undefined>(WINDOW_LAYOUT);
  // @req FR-911, FR-500: Setup has a stage plan only in the wide layout of the
  // window. Without the shell, `phone` tells the layout.
  const stagePlan = $derived((windowLayout?.() ?? (phone ? "phone" : "wide")) === "wide");
  const settings = $derived(displayOf(control));
  const label = $derived(control.label?.trim() ? control.label : displayLabel(control));
  const tiles = $derived(tilesOf(show, settings.group));
  const plan = $derived(planOf(show, settings.group));
  let tapped: number | null = $state(null);
  const selected = $derived(tiles.some((t) => t.fixture === tapped) ? tapped : null);

  const values = useDisplayValues(
    () => control,
    () => show,
    () => selected,
    (message) => send(message),
  );
  const bars = $derived(meterBars(show, control, values.levels));
  const details = $derived.by(() => {
    const reading = selected === null ? undefined : values.light(selected);
    return selected === null || !reading ? undefined : tileDetails(show, selected, reading);
  });

  const DARK: LightReading = {
    colour: BLACK_HEX,
    intensity: 0,
    red: 0,
    green: 0,
    blue: 0,
    dimmer: 0,
    source: null,
  };
  const lightOf = (fixture: number) => values.light(fixture) ?? DARK;

  function tap(fixture: number) {
    tapped = toggleTile(selected, fixture, settings.tap_values);
  }
</script>

{#snippet tile(t: Tile)}
  {const light = $derived(lightOf(t.fixture))}
  <button
    type="button"
    class={["tile", { chosen: selected === t.fixture }]}
    aria-label={settings.tap_values ? `${t.name}, show values` : t.name}
    aria-pressed={settings.tap_values ? selected === t.fixture : undefined}
    onclick={() => tap(t.fixture)}
  >
    <span
      class="light"
      style:--light={light.colour}
      style:--level={light.intensity}
      aria-hidden="true"
    ></span>
    {#if settings.intensity_bar}
      <span class="bar" aria-hidden="true">
        <span style:width={`${Math.round(light.intensity * 100)}%`}></span>
      </span>
    {/if}
    {#if settings.names}<span class="name">{t.name}</span>{/if}
  </button>
{/snippet}

{#snippet valuesText(d: { name: string; values: string; source: string })}
  <span class="mono">{d.values}</span>
  {#if d.source}<span class="source">{d.source}</span>{/if}
  <button type="button" class="flow" onclick={() => open?.("Signal flow", String(selected ?? ""))}>
    Open in Signal flow
  </button>
{/snippet}

<div class={["display", { framed }]} role="group" aria-label={label}>
  {#if framed}<span class="title">{label}</span>{/if}
  {#if control.kind === "Status"}
    <StatusDisplay {show} {phone} />
  {:else if control.kind === "LevelMeter"}
    <!-- @req FR-912 -->
    <div class="meters">
      {#each bars as b (b.key)}
        <div class="meter">
          <div
            class="track"
            role="meter"
            aria-label={b.name}
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={b.percent ?? 0}
          >
            <span style:height={`${b.percent ?? 0}%`}></span>
          </div>
          <span class="mono">{b.percent === null ? "–" : `${b.percent}%`}</span>
          <span class="caption" title={b.name}>{b.name}</span>
        </div>
      {:else}
        <small>Choose what the meter shows in its properties.</small>
      {/each}
    </div>
  {:else if tiles.length === 0}
    <small>Choose a group in the properties.</small>
  {:else if control.kind === "FixtureColours"}
    <!-- @req FR-909, FR-914 -->
    <div class="tiles" style:--columns={tileColumns(settings.layout, tiles.length, phone)}>
      {#each tiles as t (t.fixture)}
        {@render tile(t)}
      {/each}
    </div>
  {:else}
    <!-- @req FR-911 -->
    {#if plan.nonePlaced}
      <small>
        Place these fixtures on the stage plan in Setup
        {#if stagePlan}
          <button type="button" class="flow" onclick={() => open?.("Setup", "Stage plan")}>
            Stage plan
          </button>
        {/if}
      </small>
    {:else}
      <div class={["plan", { phone }]}>
        {#each plan.placed as t (t.fixture)}
          <div class="spot" style:left={`${t.x}%`} style:top={`${t.y}%`}>
            {@render tile(t)}
          </div>
        {/each}
        <span class="audience" aria-hidden="true">Audience</span>
      </div>
    {/if}
    {#if plan.unplaced.length > 0}
      <div class="unplaced">
        <span class="caption">not on the plan</span>
        {#each plan.unplaced as t (t.fixture)}
          <div class="spot">{@render tile(t)}</div>
        {/each}
      </div>
    {/if}
  {/if}
  {#if details && !phone}
    <!-- @req FR-910 -->
    <div class="details">
      <strong>{details.name}</strong>
      {@render valuesText(details)}
    </div>
  {/if}
</div>
{#if details && phone}
  <PhoneSheet title={details.name} onclose={() => (tapped = null)}>
    <div class="readout">{@render valuesText(details)}</div>
  </PhoneSheet>
{/if}

<style>
  .display {
    flex: 1;
    min-height: 0;
    min-width: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow: hidden;
  }
  .display.framed {
    height: 100%;
    padding: 8px 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 10px;
  }
  .title {
    flex: none;
    font-size: 13px;
    font-weight: 600;
  }
  small {
    color: var(--muted);
  }
  .tiles {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-auto-rows: minmax(24px, 1fr);
    gap: 5px;
  }
  .tile {
    height: 100%;
    width: 100%;
    min-width: 0;
    min-height: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 2px;
    padding: 2px;
    background: var(--bg);
    border: 2px solid var(--line);
    border-radius: 6px;
  }
  .tile.chosen {
    border-color: var(--accent);
  }
  .light {
    flex: 1;
    min-height: 8px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--light) calc(var(--level) * 100%), var(--black));
    box-shadow: 0 0 10px color-mix(in srgb, var(--light) calc(var(--level) * 35%), transparent);
  }
  .bar {
    flex: none;
    height: 3px;
    background: var(--surface-2);
    border-radius: 2px;
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 3px;
    background: var(--muted);
  }
  .name {
    font-size: 10px;
    line-height: 1.1;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .plan {
    flex: 1;
    min-height: 90px;
    position: relative;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .plan.phone {
    flex: none;
    aspect-ratio: 16 / 9;
  }
  .plan .spot {
    position: absolute;
    transform: translate(-50%, -50%);
  }
  .spot {
    width: 32px;
    height: 34px;
  }
  .audience {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 2px;
    text-align: center;
    font-size: 10px;
    color: var(--faint);
    pointer-events: none;
  }
  .unplaced {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }
  .caption {
    font-size: 11px;
    color: var(--muted);
  }
  .meters {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 10px;
    overflow-x: auto;
  }
  .meter {
    min-width: 40px;
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    font-size: 11px;
  }
  .meter .caption {
    max-width: 90px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .track {
    flex: 1;
    min-height: 20px;
    width: 12px;
    display: flex;
    align-items: flex-end;
    background: var(--surface-2);
    border-radius: 3px;
    overflow: hidden;
  }
  .track span {
    width: 100%;
    background: var(--accent-text);
  }
  .details,
  .readout {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    font-size: 12px;
  }
  .details {
    flex: none;
  }
  .source {
    color: var(--accent-text);
  }
  .flow {
    background: transparent;
    border: 0;
    padding: 0;
    color: var(--accent-text);
    text-decoration: underline;
    font-size: inherit;
  }
</style>
