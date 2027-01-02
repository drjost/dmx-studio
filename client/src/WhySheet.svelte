<script lang="ts">
  // "Why this value?": every source of one channel, the winner, the rule,
  // the masters and the DMX value, read from the Signal flow report of its
  // fixture (US-149; ADR-0060). Opens from the source label in every layout.
  import Panel from "./screens/Panel.svelte";
  import type { ChannelsReport } from "./protocol/ChannelsReport";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FlowReport } from "./protocol/FlowReport";
  import type { State } from "./protocol/State";
  import {
    addressText,
    channelKind,
    explain,
    faderOutput,
    faderValue,
    isByHand,
    isVirtualFader,
    setByHandMessages,
    whyWatch,
    type Fader,
  } from "./lib/channelsview";

  let {
    show,
    universe,
    fader,
    flow,
    report,
    mode,
    send,
    onsignalflow,
    onclose,
  }: {
    show: State;
    universe: number;
    fader: Fader;
    flow: FlowReport | undefined;
    report: ChannelsReport | undefined;
    mode: "sheet" | "drawer" | "side";
    send: (message: ClientMessage) => void;
    onsignalflow: (fixture: number | undefined) => void;
    onclose: () => void;
  } = $props();

  // @req FR-347
  $effect(() => {
    send(whyWatch(fader));
    return () => send({ type: "WatchFlow", query: null });
  });

  const fixture = $derived(show.fixtures.find((f) => f.id === fader.fixtures[0]));
  const channel = $derived(
    flow?.fixtures
      .find((f) => f.fixture === fader.fixtures[0])
      ?.channels.find((c) => c.attribute === fader.attribute),
  );
  const why = $derived(channel ? explain(channel, show) : undefined);
  const output = $derived(
    report ? faderOutput(faderValue(report.output, fader), fader) : undefined,
  );

  // @req FR-348
  function setByHand() {
    for (const m of setByHandMessages(universe, fader, report)) send(m);
    onclose();
  }
</script>

<!-- @req FR-1403 -->
{#snippet sent(out: { percent: number; dmx: string })}
  <p class="outputline">
    <strong>Output:</strong>
    <span class="pctvalue">{out.percent}%</span>
    {#if out.dmx}<small>DMX {out.dmx}</small>{/if}
  </p>
{/snippet}

<Panel title="Why this value?" {mode} {onclose}>
  <dl class="facts">
    <dt>Fixture</dt>
    <dd>
      {fader.fixtures
        .map((id) => show.fixtures.find((f) => f.id === id)?.name ?? `#${id}`)
        .join(", ") || "None (free channel)"}
    </dd>
    <dt>Function</dt>
    <dd>{channelKind(fader.attribute).name}</dd>
    <dt>Address</dt>
    <!-- @req FR-1608 -->
    <dd>{isVirtualFader(fader) ? "" : `U${universe} · `}{addressText(fader)}</dd>
  </dl>

  {#if fixture && !why}
    <p class="empty">Loading…</p>
  {:else if why}
    <h3>Sources</h3>
    {#if why.sources.length === 0}
      <p class="empty">Nothing sends to this channel.</p>
    {:else}
      <ul class="list sources">
        {#each why.sources as s, i (i)}
          <li class={{ wins: s.wins }}>
            <span class="grow">{s.text}</span>
            <span class="meta">{s.route}</span>
            <!-- @req FR-1560 -->
            <span class="value">
              {s.value}
              {#if s.dmx}<small>DMX {s.dmx}</small>{/if}
            </span>
            {#if s.wins}<span class="tag">wins</span>{/if}
          </li>
        {/each}
      </ul>
    {/if}
    <p><strong>Mix rule:</strong> {why.rule}</p>
    <p>
      <strong>Masters:</strong>
      {why.masters.length > 0 ? why.masters.join(" · ") : "none"}
    </p>
    {@render sent(why)}
  {:else}
    <p>
      <strong>Mix rule:</strong>
      {isByHand(show, universe, fader) ? "set by hand" : "nothing sends"}
    </p>
    {#if output}{@render sent(output)}{/if}
  {/if}

  <div class="actions">
    <button type="button" onclick={() => onsignalflow(fixture?.id)}>Open Signal flow</button>
    <button type="button" class="primary" onclick={setByHand} disabled={!report}>
      Set by hand
    </button>
  </div>
</Panel>

<style>
  .facts {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px var(--pad);
    margin: 0 0 var(--gap);
  }
  .facts dt {
    color: var(--muted);
  }
  .facts dd {
    margin: 0;
  }
  .sources li {
    gap: var(--gap);
  }
  .sources li.wins {
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .value,
  .outputline {
    font-variant-numeric: tabular-nums;
  }
  .value {
    display: grid;
    text-align: right;
    white-space: nowrap;
  }
  .value small,
  .outputline small {
    color: var(--muted);
  }
  .tag {
    color: var(--accent);
    font-weight: 600;
  }
  .primary {
    background: var(--accent);
    color: var(--accent-ink);
    border-color: var(--accent);
  }
</style>
