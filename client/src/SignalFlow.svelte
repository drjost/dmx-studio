<script lang="ts">
  // Signal flow: per fixture or per control, every source of each channel,
  // the rule, the processing, the masters and the DMX output (US-121,
  // US-122; ADR-0060). Shown, not patched (Q-226). A standalone screen for
  // the shell's screen slot (ADR-0063); also the content of the 'Why' sheet.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FlowQuery } from "./protocol/FlowQuery";
  import type { FlowReport } from "./protocol/FlowReport";
  import type { MuteTarget } from "./protocol/MuteTarget";
  import type { State } from "./protocol/State";
  import {
    addressLabel,
    fixtureDarkness,
    flowSources,
    isMuted,
    isSoloed,
    masterLabel,
    muteMessage,
    processingLabel,
    ruleLabel,
    soloMessage,
    sourceLabel,
    watchMessage,
  } from "./lib/mixing";

  let {
    show,
    send,
    report,
    connected,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    report: FlowReport | undefined;
    connected: boolean;
  } = $props();

  let by: "fixture" | "control" = $state("fixture");
  let fixture: number | null = $state(null);
  let source: string | null = $state(null);

  const query: FlowQuery | null = $derived(
    by === "fixture"
      ? fixture === null
        ? null
        : { Fixtures: { fixtures: [fixture] } }
      : source === null
        ? null
        : { Source: { name: source } },
  );

  // @req FR-374, FR-378
  $effect(() => {
    if (!connected) return;
    send(watchMessage(query));
  });
  $effect(() => () => send(watchMessage(null)));

  const shown = $derived(
    report && JSON.stringify(report.query) === JSON.stringify(query) ? report : undefined,
  );

  function target(id: number): MuteTarget {
    return { kind: "Fixture", id };
  }
</script>

<section class="flow">
  <div class="heading">
    <h2>Signal flow</h2>
    <div class="toolbar" role="tablist">
      <button role="tab" aria-selected={by === "fixture"} onclick={() => (by = "fixture")}>
        By fixture
      </button>
      <button role="tab" aria-selected={by === "control"} onclick={() => (by = "control")}>
        By control
      </button>
    </div>
  </div>

  <div class="columns">
    <ul class="list pickers">
      {#if by === "fixture"}
        {#each show.fixtures as f (f.id)}
          <li class={{ picked: fixture === f.id, dark: fixtureDarkness(show, f.id) !== null }}>
            <button class="pick" onclick={() => (fixture = f.id)}>
              <span class="grow">{f.name}</span>
              <!-- @req FR-370 -->
              {#if fixtureDarkness(show, f.id)}<span class="tag">
                  {fixtureDarkness(show, f.id)}
                </span>{/if}
            </button>
            <!-- @req FR-366, FR-367 -->
            <button
              class={["ms", { on: isMuted(show, target(f.id)) }]}
              aria-pressed={isMuted(show, target(f.id))}
              aria-label={`Mute ${f.name}`}
              onclick={() => send(muteMessage(target(f.id), !isMuted(show, target(f.id))))}
            >
              M
            </button>
            <button
              class={["ms", "solo", { on: isSoloed(show, target(f.id)) }]}
              aria-pressed={isSoloed(show, target(f.id))}
              aria-label={`Solo ${f.name}`}
              onclick={() => send(soloMessage(target(f.id), !isSoloed(show, target(f.id))))}
            >
              S
            </button>
          </li>
        {/each}
      {:else}
        {#each flowSources(show) as s (s.name)}
          <li class={{ picked: source === s.name }}>
            <button class="pick" onclick={() => (source = s.name)}>
              <span class="grow">{s.name}</span>
              <span class="meta">{s.kind}</span>
            </button>
          </li>
        {:else}
          <li><span class="empty">No controls with a link and no running animations.</span></li>
        {/each}
      {/if}
    </ul>

    <div class="report">
      {#if query === null}
        <p class="empty">Pick a {by} to see where its values come from.</p>
      {:else if !shown}
        <p class="empty">Loading …</p>
      {:else if shown.fixtures.length === 0}
        <!-- @req FR-378 -->
        <p class="empty">It reaches no fixture channel.</p>
      {:else}
        {#each shown.fixtures as f (f.fixture)}
          {#if by === "control"}<h3>{f.name}</h3>{/if}
          <ul class="list channels">
            {#each f.channels as c (c.attribute)}
              <li>
                <div class="row">
                  <span class="attribute">{c.attribute}</span>
                  <!-- @req FR-375 -->
                  <span class={["rule", c.rule]}>{ruleLabel(c.rule)}</span>
                  <!-- @req FR-377, NFR-044 -->
                  <span class="meta">{addressLabel(c)} → {c.dmx.join("/")}</span>
                  <meter min="0" max="255" value={c.dmx[0] ?? 0}></meter>
                </div>
                <!-- @req FR-374 -->
                {#if c.sources.length > 0}
                  <ul class="sources">
                    {#each c.sources as s, i (i)}
                      <li class={{ counts: s.counts }}>
                        {sourceLabel(s)}
                        {#if !s.counts}<span class="overruled">overruled</span>{/if}
                      </li>
                    {/each}
                  </ul>
                {/if}
                <!-- @req FR-376 -->
                {#if c.processing && processingLabel(c.processing.processing)}
                  <p class="hint">
                    {c.processing.group} › {c.processing.channel}: {processingLabel(
                      c.processing.processing,
                    )}
                  </p>
                {/if}
                {#if c.modifiers.length > 0}
                  <p class="hint">Changed by {c.modifiers.join(", ")}</p>
                {/if}
                {#if c.masters.length > 0}
                  <p class="hint">{c.masters.map(masterLabel).join(" · ")}</p>
                {/if}
              </li>
            {/each}
          </ul>
        {/each}
      {/if}
    </div>
  </div>
</section>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .columns {
    display: grid;
    grid-template-columns: minmax(10rem, 1fr) 2fr;
    gap: var(--pad);
  }
  @media (max-width: 1023px) {
    .columns {
      grid-template-columns: 1fr;
    }
  }
  .pick {
    flex: 1;
    min-width: 0;
    justify-content: space-between;
    gap: var(--gap);
    padding: 0;
    background: transparent;
    border: 0;
    text-align: left;
  }
  .picked .grow {
    color: var(--accent);
  }
  .dark .grow {
    color: var(--muted);
  }
  .tag {
    font-size: var(--fs-label);
    color: var(--danger);
  }
  .ms {
    min-width: var(--control-h);
    padding: 0 6px;
    font-weight: 600;
  }
  .ms.on {
    background: var(--danger-bg);
    border-color: var(--danger-line);
    color: var(--danger);
  }
  .ms.solo.on {
    background: var(--accent-bg);
    border-color: var(--accent);
    color: var(--accent);
  }
  .channels > li {
    flex-direction: column;
    align-items: stretch;
    padding-block: 6px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
  .attribute {
    flex: 1;
    font-weight: 600;
  }
  .rule {
    font-size: var(--fs-label);
    text-transform: uppercase;
    color: var(--info);
  }
  .rule.ByHand {
    color: var(--accent);
  }
  .rule.Nothing {
    color: var(--muted);
  }
  meter {
    width: 5rem;
  }
  .sources {
    margin: 2px 0 0;
    padding-left: var(--pad);
    font-size: var(--fs-small);
    color: var(--muted);
  }
  .sources .counts {
    color: var(--text);
  }
  .overruled {
    margin-left: var(--gap);
    font-size: var(--fs-label);
    color: var(--muted);
  }
</style>
