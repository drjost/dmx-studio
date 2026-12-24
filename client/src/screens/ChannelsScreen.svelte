<script lang="ts">
  // Channels (UI concept 2, US-145 to US-150): every channel of a universe
  // as a vertical fader under the band of its fixture, with its function,
  // its value before the masters, its source and "Why this value?"; group
  // strips and the group mixer before the fixtures (ADR-0060, ADR-0063,
  // ADR-0072).
  import FixtureProperties from "../FixtureProperties.svelte";
  import GroupMixer from "../GroupMixer.svelte";
  import GroupStrips from "../GroupStrips.svelte";
  import WhySheet from "../WhySheet.svelte";
  import type { Attribute } from "../protocol/Attribute";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import {
    bandTitle,
    bands,
    channelKind,
    channelsWatchMessage,
    faderMessages,
    faderValue,
    filterBands,
    groupStrips,
    handCount,
    isByHand,
    lowered,
    parseFilter,
    percent,
    releaseAllMessages,
    releaseMessages,
    sourceText,
    swatch,
    type Fader,
  } from "../lib/channelsview";
  import { propertyMessage } from "../lib/mixing";
  import { attributesOf, levelOf } from "../lib/show";
  import type { ScreenContext } from "./context";

  let { ctx }: { ctx: ScreenContext } = $props();

  const universes = $derived(
    [
      ...new Set([
        ...ctx.show.fixtures.map((f) => f.universe),
        ...ctx.show.universes.map((u) => u.universe),
      ]),
    ].sort((a, b) => a - b),
  );
  let chosen: number | undefined = $state();
  const universe = $derived(chosen ?? universes[0] ?? 1);

  let filterText = $state("");
  let usedOnly = $state(true);
  let view: "Both" | "Groups" | "Fixtures" = $state("Both");
  let why: Fader | undefined = $state();
  let opened: number | undefined = $state();

  // @req FR-337, NFR-042
  $effect(() => {
    if (!ctx.connected) return;
    ctx.send(channelsWatchMessage(universe));
    return () => ctx.send(channelsWatchMessage(null));
  });

  const report = $derived(ctx.channels?.universe === universe ? ctx.channels : undefined);
  // @req FR-330: values before the masters; the state's output until a report comes.
  const values = $derived(
    report?.before ??
      ctx.show.universes.find((u) => u.universe === universe)?.values ??
      new Array<number>(512).fill(0),
  );
  const filter = $derived(parseFilter(filterText));
  const shown = $derived(filterBands(ctx.show, bands(ctx.show, universe, usedOnly), filter));
  const strips = $derived(groupStrips(ctx.show, universe, filter));
  // Each band with its swatch and each fader with its value, function and
  // whether it is set by hand.
  const drawn = $derived(
    shown.map((band) => ({
      band,
      colour: swatch(band, values),
      faders: band.faders.map((fader) => ({
        fader,
        value: faderValue(values, fader),
        kind: channelKind(fader.attribute, fader.name ?? null),
        hand: isByHand(ctx.show, universe, fader),
      })),
    })),
  );
  const handSet = $derived(handCount(ctx.show));

  function sendAll(messages: ClientMessage[]) {
    for (const m of messages) ctx.send(m);
  }

  // @req FR-339
  function move(fader: Fader, event: Event) {
    sendAll(faderMessages(universe, fader, Number((event.target as HTMLInputElement).value)));
  }

  /** The light colour with a brightness that follows the value (FR-335). */
  function glow(fader: Fader): string | undefined {
    const light = channelKind(fader.attribute).light;
    if (!light) return undefined;
    const share = Math.max(0.15, faderValue(values, fader) / fader.max);
    return `color: ${light}; opacity: ${share.toFixed(2)}`;
  }

  // Interim (Q-277): several fixtures selected in Setup set at once.
  const attributes = $derived(attributesOf(ctx.show, ctx.selection));
  function setSelected(attribute: Attribute, event: Event) {
    const level = Number((event.target as HTMLInputElement).value);
    // @req FR-535
    ctx.send(propertyMessage(ctx.selection, attribute, level));
  }
</script>

<section class="channels">
  <div class="bar">
    <label class="universe">
      Universe
      <select
        value={universe}
        onchange={(e) => (chosen = Number((e.target as HTMLSelectElement).value))}
      >
        {#each universes.length > 0 ? universes : [1] as u (u)}
          <option value={u}>{u}</option>
        {/each}
      </select>
    </label>
    <!-- @req FR-346 -->
    <label class="filter">
      <span class="visually-hidden">Filter</span>
      <input
        type="search"
        placeholder="Filter: name, type, group or 21-30"
        bind:value={filterText}
      />
    </label>
    <!-- @req FR-334 -->
    <button
      type="button"
      class={["switch", { off: !usedOnly }]}
      aria-pressed={usedOnly}
      onclick={() => (usedOnly = !usedOnly)}
    >
      Used only
    </button>
    <!-- @req FR-344 -->
    <div class="toolbar" role="tablist" aria-label="Show">
      {#each ["Both", "Groups", "Fixtures"] as const as v (v)}
        <button role="tab" aria-selected={view === v} onclick={() => (view = v)}>{v}</button>
      {/each}
    </div>
    <!-- @req FR-343 -->
    <span class="count" aria-live="polite">{handSet} set by hand</span>
    <button
      type="button"
      disabled={handSet === 0}
      onclick={() => sendAll(releaseAllMessages(ctx.show))}
    >
      Release all
    </button>
  </div>

  {#if view !== "Fixtures"}
    <GroupStrips {strips} send={ctx.send} />
    <!-- @req FR-350, FR-537, FR-541 -->
    <GroupMixer show={ctx.show} send={ctx.send} />
  {/if}

  {#if view !== "Groups"}
    {#if shown.length === 0}
      <p class="empty">
        {filter.kind === "none"
          ? "No fixtures in this universe. Add them under Setup or switch off 'Used only'."
          : "No channel matches the filter."}
      </p>
    {/if}
    <div class="bands">
      {#each drawn as { band, colour, faders } (`${band.kind}-${band.first}`)}
        <div class={["band", band.kind]} role="group" aria-label={bandTitle(band)}>
          {#if band.kind === "fixtures"}
            <!-- @req FR-331, FR-332, FR-349 -->
            <button
              type="button"
              class="title"
              style={`border-color: ${band.colour}`}
              title="Fixture properties"
              onclick={() => (opened = band.fixtures[0]?.id)}
              oncontextmenu={(e) => {
                e.preventDefault();
                opened = band.fixtures[0]?.id;
              }}
            >
              <span class="grow">{bandTitle(band)}</span>
              <!-- @req FR-333 -->
              {#if colour}
                <span class="swatch" style={`background: ${colour}`} aria-hidden="true"></span>
              {/if}
            </button>
          {:else}
            <div class="title free">{bandTitle(band)}</div>
          {/if}
          <div class="faders">
            {#each faders as { fader, value, kind, hand } (fader.addresses.join("/"))}
              <div class={["fader", { hand, shared: band.kind === "fixtures" && band.shared }]}>
                <!-- @req FR-335, NFR-043 -->
                <span class="symbol" style={glow(fader)} aria-hidden="true">{kind.symbol}</span>
                <span class="name">{kind.name}</span>
                <!-- @req FR-330, FR-336, FR-337 -->
                <input
                  type="range"
                  min="0"
                  max={fader.max}
                  step="1"
                  aria-label={`${kind.name} ${fader.addresses.join("/")}`}
                  {value}
                  oninput={(e) => move(fader, e)}
                />
                <output class="value">{value}</output>
                <span class="percent">{percent(value, fader.max)} %</span>
                {#if lowered(report, fader)}
                  <span class="lowered" title="A master lowers the output">▼ master</span>
                {/if}
                <span class="address">{fader.addresses.join("/")}</span>
                {#if hand}
                  <!-- @req FR-341, NFR-043 -->
                  <button
                    type="button"
                    class="release"
                    aria-label={`Release ${fader.addresses.join("/")}`}
                    onclick={() => sendAll(releaseMessages(universe, fader))}
                  >
                    By hand ×
                  </button>
                {/if}
                <!-- @req FR-338, FR-347 -->
                <button
                  type="button"
                  class="source"
                  title="Why this value?"
                  onclick={() => (why = fader)}
                >
                  {sourceText(report, fader) || "–"}
                </button>
              </div>
            {/each}
          </div>
        </div>
      {/each}
    </div>
  {/if}

  {#if attributes.length > 0}
    <details class="selected">
      <summary>Selected fixtures ({ctx.selection.length})</summary>
      <div class="list">
        {#each attributes as attribute (attribute)}
          <label class="row">
            <span>{attribute}</span>
            <input
              type="range"
              min="0"
              max="100"
              step="1"
              value={levelOf(ctx.show, ctx.selection, attribute)}
              oninput={(e) => setSelected(attribute, e)}
            />
            <output>{Math.round(levelOf(ctx.show, ctx.selection, attribute))} %</output>
          </label>
        {/each}
      </div>
      <button type="button" onclick={() => ctx.select([])}>Clear selection</button>
    </details>
  {/if}
</section>

{#if why}
  <WhySheet
    show={ctx.show}
    {universe}
    fader={why}
    flow={ctx.flow}
    {report}
    mode={ctx.panels}
    send={ctx.send}
    onsignalflow={() => {
      why = undefined;
      ctx.open("Signal flow");
    }}
    onclose={() => (why = undefined)}
  />
{/if}

{#if opened !== undefined}
  <FixtureProperties
    show={ctx.show}
    id={opened}
    mode={ctx.panels}
    send={ctx.send}
    onsetup={() => {
      opened = undefined;
      ctx.open("Setup");
    }}
    onclose={() => (opened = undefined)}
  />
{/if}

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap);
    margin-bottom: var(--pad);
  }
  .universe {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }
  .filter {
    flex: 1 1 12rem;
  }
  .filter input {
    width: 100%;
    box-sizing: border-box;
  }
  .count {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .bands {
    display: flex;
    flex-wrap: wrap;
    gap: var(--pad);
  }
  .band {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    min-width: 0;
    max-width: 100%;
  }
  .title {
    display: flex;
    width: 100%;
    justify-content: space-between;
    gap: var(--gap);
    padding: 4px 8px;
    background: transparent;
    border: 0;
    border-bottom: 3px solid var(--line-strong);
    border-radius: var(--radius) var(--radius) 0 0;
    font-weight: 600;
    text-align: left;
  }
  .title.free {
    color: var(--muted);
    font-weight: 400;
  }
  .swatch {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 1px solid var(--control-line);
  }
  .faders {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: var(--gap);
  }
  .fader {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    width: 4.25rem;
    padding: 2px 0;
    border-radius: 4px;
    font-size: var(--fs-label);
  }
  .fader.hand {
    background: var(--accent-bg);
    box-shadow: inset 0 -3px 0 var(--accent);
  }
  .fader.shared {
    outline: 1px dashed var(--control-line);
  }
  .symbol {
    font-size: 26px;
    line-height: 1;
    color: var(--label);
  }
  .name {
    font-weight: 600;
    text-align: center;
  }
  .fader input {
    writing-mode: vertical-lr;
    direction: rtl;
    height: 140px;
    width: var(--touch);
  }
  .value {
    font-variant-numeric: tabular-nums;
    font-size: var(--fs);
  }
  .percent,
  .address {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .lowered {
    color: var(--info);
  }
  .release {
    min-height: var(--control-h);
    padding: 0 4px;
    font-size: var(--fs-label);
    border-color: var(--accent);
    color: var(--accent);
  }
  .source {
    min-height: var(--control-h);
    max-width: 100%;
    padding: 0 4px;
    overflow: hidden;
    text-overflow: ellipsis;
    background: transparent;
    border-color: var(--line-strong);
    font-size: var(--fs-label);
  }
  .selected {
    margin-top: var(--pad);
  }
  .row {
    display: flex;
    min-height: var(--row-h);
    flex-direction: row;
    align-items: center;
    gap: var(--pad);
    padding: 0 10px;
  }
  .row span {
    width: 5.5rem;
  }
  .row input {
    flex: 1;
  }
  @media (pointer: coarse) {
    .source,
    .release {
      min-height: var(--touch);
    }
  }
</style>
