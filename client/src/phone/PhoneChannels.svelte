<script lang="ts">
  // Channels on the phone (board Phone, FR-330 to FR-349): a filter, the
  // channels of every fixture as rows with a slider, the value and either HAND
  // (set by hand, tap to release) or Why (opens the sheet with the sources).
  import type { ClientMessage } from "../protocol/ClientMessage";
  import {
    bands,
    channelKind,
    channelsWatchMessage,
    explain,
    faderMessages,
    faderValue,
    filterBands,
    handCount,
    isByHand,
    parseFilter,
    pickColourMessages,
    pickerHex,
    releaseAllMessages,
    releaseMessages,
    setByHandMessages,
    swatch,
    whyWatch,
    type Fader,
  } from "../lib/channelsview";
  import ColourSwatch from "../components/ColourSwatch.svelte";
  import { fixtureColour } from "../lib/groupcolours";
  import { channelRange, functionColour, ruleWords } from "../lib/phone";
  import type { ScreenContext } from "../screens/context";
  import PhoneSheet from "./PhoneSheet.svelte";

  let { ctx }: { ctx: ScreenContext } = $props();

  const universes = $derived(
    [
      ...new Set([
        ...ctx.show.fixtures.map((f) => f.universe),
        ...ctx.show.universes.map((u) => u.universe),
      ]),
    ].sort((a, b) => a - b),
  );

  let filterText = $state("");
  /** The fader whose Why sheet is open, with its universe. */
  let why: { fader: Fader; universe: number } | undefined = $state();

  // The live values come for one universe at a time (ADR-0072): the one of the open sheet,
  // else the first; the other universes show the output.
  const watched = $derived(why?.universe ?? universes[0] ?? 1);
  // @req FR-337, NFR-042
  $effect(() => {
    if (!ctx.connected) return;
    ctx.send(channelsWatchMessage(watched));
    return () => ctx.send(channelsWatchMessage(null));
  });
  const report = $derived(ctx.channels?.universe === watched ? ctx.channels : undefined);

  function valuesOf(universe: number): number[] {
    if (universe === watched && report) return report.before;
    return (
      ctx.show.universes.find((u) => u.universe === universe)?.values ??
      new Array<number>(512).fill(0)
    );
  }

  const filter = $derived(parseFilter(filterText));
  // @req FR-334, FR-346
  const groups = $derived(
    universes.flatMap((universe) => {
      const values = valuesOf(universe);
      return filterBands(ctx.show, bands(ctx.show, universe, true), filter)
        .filter((b) => b.kind === "fixtures")
        .map((band) => ({
          universe,
          band,
          colour: fixtureColour(ctx.show, band.fixtures[0]?.id ?? -1),
          light: swatch(band, values),
          picker: pickerHex(band, values),
          rows: band.faders.map((fader) => {
            const kind = channelKind(fader.attribute, fader.name ?? null);
            return {
              fader,
              kind,
              value: faderValue(values, fader),
              hand: isByHand(ctx.show, universe, fader),
              colour: functionColour(fader.attribute, kind.light),
            };
          }),
        }));
    }),
  );
  const handSet = $derived(handCount(ctx.show));

  function sendAll(messages: ClientMessage[]) {
    for (const m of messages) ctx.send(m);
  }

  // @req FR-339
  function move(universe: number, fader: Fader, event: Event) {
    sendAll(faderMessages(universe, fader, Number((event.target as HTMLInputElement).value)));
  }

  // The sheet: the Signal flow report of the fixture of the channel (FR-347).
  $effect(() => {
    if (!why) return;
    ctx.send(whyWatch(why.fader));
    return () => ctx.send({ type: "WatchFlow", query: null });
  });
  const fixture = $derived(ctx.show.fixtures.find((f) => f.id === why?.fader.fixtures[0]));
  const channel = $derived(
    why
      ? ctx.flow?.fixtures
          .find((f) => f.fixture === why!.fader.fixtures[0])
          ?.channels.find((c) => c.attribute === why!.fader.attribute)
      : undefined,
  );
  const explained = $derived(channel ? explain(channel) : undefined);
  const rule = $derived(channel ? ruleWords(channel.rule) : undefined);
  const output = $derived(why && report ? faderValue(report.output, why.fader) : undefined);

  // @req FR-348
  function setByHand() {
    if (!why) return;
    sendAll(setByHandMessages(why.universe, why.fader, report));
    why = undefined;
  }
</script>

<div class="bar">
  <!-- @req FR-346 -->
  <input
    class="pfield"
    type="search"
    placeholder="Fixture or channel, e.g. front, 21-30"
    aria-label="Filter channels"
    bind:value={filterText}
  />
  {#if handSet > 0}
    <!-- @req FR-343 -->
    <button type="button" class="release" onclick={() => sendAll(releaseAllMessages(ctx.show))}>
      Release all
    </button>
  {/if}
</div>

<div class="scroll">
  {#if groups.length === 0}
    <p class="empty">
      {filter.kind === "none"
        ? "No fixtures yet. Add them under Setup."
        : "No channel matches the filter."}
    </p>
  {/if}
  {#each groups as { universe, band, colour, light, picker, rows } (`${universe}-${band.first}`)}
    <!-- @req FR-331, FR-332 -->
    <div class="head">
      <span class="swatch" style:background={colour}></span>
      <strong>{band.fixtures.map((f) => f.name).join(", ")}</strong>
      <span class="mono range">
        {channelRange(universe, band.first, band.last - band.first + 1)}
      </span>
      {#if light}
        <!-- @req FR-333, FR-724 -->
        <span class="pick">
          <ColourSwatch
            colour={light}
            value={picker}
            label={`Colour of ${band.fixtures.map((f) => f.name).join(", ")}`}
            size={36}
            onpick={(c) =>
              sendAll(
                pickColourMessages(
                  ctx.show,
                  band.fixtures.map((f) => f.id),
                  ctx.selection,
                  c,
                ),
              )}
          />
        </span>
      {/if}
    </div>
    {#each rows as { fader, kind, value, hand, colour: fn } (fader.addresses.join("/"))}
      <div class="row">
        <span class="mono addr">{fader.addresses[0]}</span>
        <span class="fn" style:color={fn}>{kind.name}</span>
        <!-- @req FR-330, FR-336 -->
        <input
          type="range"
          min="0"
          max={fader.max}
          step="1"
          {value}
          aria-label={`${band.fixtures[0]?.name ?? "Channel"} ${kind.name}`}
          style:accent-color={hand ? "var(--warn-text)" : fn}
          style:--fader-fill={hand ? "var(--warn-text)" : fn}
          oninput={(e) => move(universe, fader, e)}
        />
        <span class={["mono", "val", { hand }]}>{value}</span>
        {#if hand}
          <!-- @req FR-341 -->
          <button
            type="button"
            class="handbtn"
            title="Set by hand – release"
            aria-label={`Release ${kind.name} ${fader.addresses.join("/")}`}
            onclick={() => sendAll(releaseMessages(universe, fader))}
          >
            HAND
          </button>
        {:else}
          <!-- @req FR-338, FR-347 -->
          <button
            type="button"
            class="whybtn"
            aria-label={`Why does ${kind.name} ${fader.addresses.join("/")} have this value?`}
            onclick={() => (why = { fader, universe })}
          >
            Why
          </button>
        {/if}
      </div>
    {/each}
  {/each}
</div>

{#if why}
  <!-- @req FR-347, FR-348 -->
  <PhoneSheet
    title={`Why ${explained?.dmx ?? output ?? ""}?`}
    sub={`${fixture?.name ?? "Free channel"} · ${channelKind(why.fader.attribute, why.fader.name ?? null).name} · address ${why.fader.addresses.join("/")}`}
    onclose={() => (why = undefined)}
  >
    {#if explained}
      {#each explained.sources as s, i (i)}
        <div class={["source", { wins: s.wins }]}>
          <span class="chip" aria-hidden="true"></span>
          <span class="who">
            <span class="sname">{s.text}</span>
            <span class="via">{s.route === "direct" ? "scene value" : s.route}</span>
          </span>
          <span class="mono sval">{s.value}</span>
        </div>
      {:else}
        <div class="source">
          <span class="who">
            <span class="sname">Nothing sends to this channel</span>
            <span class="via">no scene, control or animation</span>
          </span>
        </div>
      {/each}
      {#if rule}
        <div class="rule"><strong>{rule.name}</strong><span>{rule.hint}</span></div>
      {/if}
      <div class="masters">
        <span>
          {explained.masters.length > 0
            ? explained.masters.join(" · ").replace(/^./, (c) => c.toUpperCase())
            : "Masters do not change it"}
        </span>
        <span class="mono dmx">DMX {explained.dmx}</span>
      </div>
    {:else}
      <p class="empty">Loading …</p>
    {/if}
    <div class="actions">
      <button type="button" class="takeover" disabled={!report} onclick={setByHand}>
        Set by hand
      </button>
      <button
        type="button"
        class="flow"
        onclick={() => {
          why = undefined;
          ctx.open("Signal flow");
        }}
      >
        Full signal flow
      </button>
    </div>
  </PhoneSheet>
{/if}

<style>
  .bar {
    flex-shrink: 0;
    display: flex;
    gap: 8px;
    padding: 8px 12px;
  }
  .bar input {
    flex: 1;
    min-width: 0;
  }
  .release {
    height: 44px;
    padding: 0 12px;
    border-radius: 10px;
    border-color: #8a6418;
    background: #2a2010;
    color: var(--warn-text);
    font-size: 13px;
    font-weight: 700;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 12px 12px;
  }
  .empty {
    margin: 12px 2px;
    color: var(--muted);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 2px 4px;
  }
  .head strong {
    font-size: 13px;
  }
  .swatch {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .pick {
    margin-left: auto;
  }
  .range {
    font-size: 11px;
    color: var(--muted);
  }
  .row {
    display: grid;
    grid-template-columns: 40px 64px 1fr 36px 44px;
    align-items: center;
    gap: 6px;
    height: 48px;
    border-bottom: 1px solid var(--line-soft);
  }
  .addr {
    font-size: 12px;
    color: var(--muted);
  }
  .fn {
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row input[type="range"] {
    width: 100%;
    height: 44px;
    margin: 0;
  }
  .val {
    font-size: 12px;
    font-weight: 700;
    text-align: right;
  }
  .val.hand {
    color: var(--warn-text);
  }
  .handbtn,
  .whybtn {
    width: 44px;
    min-width: 0;
    height: 40px;
    min-height: 40px;
    padding: 0;
    border-radius: 8px;
  }
  .handbtn {
    border-color: #8a6418;
    background: #2a2010;
    color: var(--warn-text);
    font-size: 11px;
    font-weight: 800;
  }
  .whybtn {
    color: var(--accent-text);
    font-size: 13px;
    font-weight: 700;
  }
  .source {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 48px;
    padding: 6px 10px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    opacity: 0.55;
  }
  .source.wins {
    opacity: 1;
    border-color: var(--accent-text);
  }
  .chip {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    background: var(--warn);
  }
  .wins .chip {
    background: var(--accent-text);
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .sname {
    font-size: 14px;
    font-weight: 600;
  }
  .via {
    font-size: 11px;
    color: var(--muted);
  }
  .sval {
    font-size: 13px;
    font-weight: 700;
  }
  .rule {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 10px;
    background: #0f1217;
    border: 1px dashed var(--line-strong);
    font-size: 12px;
  }
  .rule span {
    color: var(--muted);
  }
  .masters {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px;
    border-radius: 10px;
    background: var(--surface-2);
    font-size: 13px;
  }
  .dmx {
    font-size: 16px;
    font-weight: 700;
    color: var(--warn);
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .actions button {
    flex: 1;
    height: 48px;
    border-radius: 10px;
    font-size: 14px;
  }
  .takeover {
    border-color: #8a6418;
    background: #2a2010;
    color: var(--warn-text);
    font-weight: 700;
  }
</style>
