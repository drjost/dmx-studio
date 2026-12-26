<script lang="ts">
  // Signal flow: per fixture or per control, every source of each channel,
  // the rule, the processing, the masters and the DMX output (US-121,
  // US-122; ADR-0060). Shown, not patched (Q-226). A standalone screen for
  // the shell's screen slot (ADR-0063); also the content of the 'Why' sheet.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FlowQuery } from "./protocol/FlowQuery";
  import type { FlowReport } from "./protocol/FlowReport";
  import type { MuteTarget } from "./protocol/MuteTarget";
  import type { FlowChannel } from "./protocol/FlowChannel";
  import type { State } from "./protocol/State";
  import "./screens/board.css";
  import { channelKind } from "./lib/channelsview";
  import { groupColour } from "./lib/groupcolours";
  import { controlRows, inputChips } from "./lib/flowidle";
  import { pageNames } from "./lib/placements";
  import {
    fixtureDarkness,
    flowSources,
    groupChannelLabel,
    isMuted,
    isSoloed,
    muteMessage,
    soloMessage,
    watchMessage,
  } from "./lib/mixing";
  import {
    FLOW_LEGEND,
    flowChain,
    flowMasters,
    flowOutput,
    flowRule,
    flowSubtitle,
    flowTitle,
    flowHint,
    flowColumns,
    kindColour,
    type SourceChip,
  } from "./lib/flowboard";

  let {
    show,
    send,
    report,
    connected,
    initial = null,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    report: FlowReport | undefined;
    connected: boolean;
    /** The fixture to trace first, e.g. from a tile of a display (FR-910). */
    initial?: number | null;
  } = $props();

  let by: "fixture" | "control" = $state("fixture");
  // svelte-ignore state_referenced_locally
  let picked: number | null = $state(initial);
  // @req FR-840: by kind and name, as a control and an instance may share one.
  let pickedSource: { kind: string; name: string } | null = $state(null);
  // The board opens with the first fixture or control already traced.
  const fixture = $derived(picked ?? show.fixtures[0]?.id ?? null);
  const controls = $derived(flowSources(show));
  const traced = $derived(
    controls.find((s) => s.kind === pickedSource?.kind && s.name === pickedSource?.name) ??
      controls[0],
  );
  const source = $derived(traced?.name ?? null);

  // By control asks for every fixture, to also show the channels the control
  // is connected to but sends nothing to (FR-716).
  const query: FlowQuery | null = $derived(
    by === "fixture"
      ? fixture === null
        ? null
        : { Fixtures: { fixtures: [fixture] } }
      : source === null
        ? null
        : { Fixtures: { fixtures: show.fixtures.map((f) => f.id) } },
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

  const title = $derived(flowTitle(show, by, fixture, source));
  const subtitle = $derived(flowSubtitle(show, by, fixture, traced?.kind));
  const cols = $derived(flowColumns(by, traced?.kind));

  interface Row {
    key: string;
    fixture: number;
    channel: FlowChannel;
    name: string;
    chips: SourceChip[];
    idle: boolean;
  }
  /** One row per fixture channel; By control: the channels the control is connected to. */
  // @req FR-715, FR-716, FR-839, FR-840
  const rows = $derived.by((): Row[] => {
    if (!shown) return [];
    if (by === "control") {
      return controlRows(show, shown.fixtures, source ?? "", traced?.kind).map((r) => ({
        ...r,
        key: `${r.fixture}-${r.channel.attribute}`,
        name: `${r.name} · ${channelKind(r.channel.attribute).name}`,
      }));
    }
    return shown.fixtures.flatMap((f) =>
      f.channels.map((c) => ({
        key: `${f.fixture}-${c.attribute}`,
        fixture: f.fixture,
        channel: c,
        name: channelKind(c.attribute).name,
        chips: inputChips(show, f.fixture, c),
        idle: false,
      })),
    );
  });
</script>

{#snippet chip(s: SourceChip)}
  <span
    class={["src", { idle: s.idle }]}
    style={`border-color: ${s.winner ? s.colour : "var(--b-line)"}; background: ${s.winner ? "var(--b-card)" : "var(--b-panel)"}; opacity: ${s.winner ? 1 : s.idle ? 0.4 : 0.55}`}
    title={s.idle
      ? "Connected to this channel but sends nothing now"
      : s.noValue
        ? "Changes the value of this channel"
        : s.winner
          ? "This value counts"
          : "Overruled by the mixing rule"}
  >
    <span class="sq" style={`background: ${s.colour}`}></span>
    <span class="sname">{s.name}</span>
    {#if s.via}<span class="via">{s.via}</span>{/if}
    {#if s.idle}
      <span class="notsending">not sending</span>
    {:else if !s.noValue}
      <span class="bar">
        <span style={`width: ${s.level}%; background: ${s.colour}`}></span>
      </span>
      <span class="mono val" style={`color: ${s.winner ? "var(--b-text)" : "var(--b-muted)"}`}>
        {s.level}%
      </span>
    {/if}
  </span>
{/snippet}

<!-- @req FR-374, FR-375, FR-376, FR-377, FR-378, FR-641 -->
<div class="board-root flow">
  <aside class="trace" aria-label="Trace">
    <div class="modes" role="tablist" aria-label="Trace by">
      <button role="tab" aria-selected={by === "fixture"} onclick={() => (by = "fixture")}>
        By fixture
      </button>
      <button role="tab" aria-selected={by === "control"} onclick={() => (by = "control")}>
        By control
      </button>
    </div>
    <div class="hint">
      {flowHint(by)}
    </div>
    <div class="items">
      {#if by === "fixture"}
        {#each show.fixtures as f (f.id)}
          {const dark = $derived(fixtureDarkness(show, f.id) !== null)}
          {const group = $derived(show.groups.find((g) => g.fixtures.includes(f.id))?.name ?? null)}
          <div class={["item", { picked: fixture === f.id }]}>
            <button class="pick" onclick={() => (picked = f.id)}>
              <span class="sq" style={`background: ${groupColour(show, group)}`}></span>
              <!-- @req FR-370 -->
              <span class={["nm", { dark }]}>{f.name}</span>
              <span class="side">{group ?? ""}</span>
            </button>
            <!-- @req FR-366, FR-367 -->
            <button
              class={["ms", { on: isMuted(show, target(f.id)) }]}
              aria-pressed={isMuted(show, target(f.id))}
              aria-label={`Mute ${f.name}`}
              title="Mute: take out of the output"
              onclick={() => send(muteMessage(target(f.id), !isMuted(show, target(f.id))))}
            >
              M
            </button>
            <button
              class={["ms", "solo", { on: isSoloed(show, target(f.id)) }]}
              aria-pressed={isSoloed(show, target(f.id))}
              aria-label={`Solo ${f.name}`}
              title="Solo: only soloed fixtures give light"
              onclick={() => send(soloMessage(target(f.id), !isSoloed(show, target(f.id))))}
            >
              S
            </button>
          </div>
        {/each}
      {:else}
        {#each controls as s (`${s.kind}-${s.name}`)}
          {const pages = $derived(s.kind === "effect" ? [] : pageNames(show.layouts, s.name))}
          <div class={["item", { picked: traced === s }]}>
            <button class="pick" onclick={() => (pickedSource = s)}>
              <span
                class="sq"
                style={`background: ${kindColour(s.kind === "control" ? "Control" : "Animation")}`}
              ></span>
              <!-- @req FR-720 -->
              <span class="nm" title={pages.join(", ")}>
                {[s.name, ...pages].join(" · ")}
              </span>
              <span class="side">{s.kind}</span>
            </button>
          </div>
        {:else}
          <span class="empty">No controls with a link and no running animations.</span>
        {/each}
      {/if}
    </div>
  </aside>

  <section class="flowmain">
    <div class="titlebar">
      <div class="titles">
        <h1>{title}</h1>
        <span class="sub">{subtitle}</span>
      </div>
      <div class="grow"></div>
      {#each FLOW_LEGEND as l (l.name)}
        <span class="legend">
          <span class="sq3" style={`background: ${l.colour}`}></span>{l.name}
        </span>
      {/each}
    </div>
    <div class="cols head">
      {#each cols as c (c)}<span>{c}</span>{/each}
    </div>
    <div class="rows">
      {#if query === null}
        <div class="empty">Pick a {by} to see where its values come from.</div>
      {:else if !shown}
        <div class="empty">Loading …</div>
      {:else if rows.length === 0 && by === "control"}
        <!-- @req FR-378 -->
        <div class="empty">
          This {traced?.kind === "effect" ? "effect instance" : "control"} reaches no fixture channel.
        </div>
      {/if}
      {#each rows as row (row.key)}
        {const c = $derived(row.channel)}
        {const rule = $derived(flowRule(c))}
        {const out = $derived(flowOutput(c))}
        {const chain = $derived(
          flowChain(c, by === "control", (g, n) => groupChannelLabel(show, g, n)),
        )}
        <div class={["cols", "row", { idle: row.idle }]}>
          <!-- @req FR-374 -->
          <div class="chips">
            <!-- @req FR-715, FR-716 -->
            {#each row.chips.filter((s) => !s.afterMix) as s, i (i)}
              {@render chip(s)}
            {/each}
          </div>
          <!-- @req FR-375 -->
          <div class="mix">
            <span class="rule">{rule.label}</span>
            <span class="rulehint">{rule.hint}</span>
          </div>
          <!-- @req FR-376 -->
          <div class="chain">
            <!-- @req FR-839: the instances that act on the mixed value. -->
            {#each row.chips.filter((s) => s.afterMix) as s, i (i)}
              {@render chip(s)}
            {/each}
            {#each chain as d (d.name)}
              <span
                class="dash"
                style={`border-color: ${d.border}; color: ${d.fg}`}
                title={d.title}
              >
                {d.name}
              </span>
            {:else}
              {#if !row.chips.some((s) => s.afterMix)}<span class="noproc">no processing</span>{/if}
            {/each}
          </div>
          <div class="masters">
            {#each flowMasters(c) as m (m.name)}
              <span class="chip" style={`background: ${m.bg}; color: ${m.fg}`}>{m.name}</span>
            {/each}
          </div>
          <!-- @req FR-377, NFR-044 -->
          <div class="out">
            <div class="oname">
              <span class="on">{row.name}{out.wide ? " 16-bit" : ""}</span>
              <span class="mono oaddr">{out.address}</span>
            </div>
            <div class="meter">
              <span style={`height: ${out.meter}%; background: ${out.colour}`}></span>
            </div>
            <span
              class="mono ov"
              style={`color: ${out.value === "0" || out.value === "0%" ? "var(--b-dim)" : "var(--b-text)"}`}
            >
              {out.value}
            </span>
          </div>
        </div>
      {/each}
    </div>
  </section>
</div>

<style>
  .flow {
    min-height: 0;
  }
  .trace {
    width: 290px;
    flex-shrink: 0;
    border-right: 1px solid var(--b-line);
    background: var(--b-panel);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .modes {
    display: flex;
    gap: 4px;
    padding: 12px 12px 8px;
  }
  .modes button {
    flex: 1;
    min-height: 0;
    height: 38px;
    border-radius: 8px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-muted);
    font-size: 13px;
    font-weight: 600;
  }
  .modes button[aria-selected="true"] {
    background: var(--b-sel);
    color: var(--b-text);
  }
  .hint {
    padding: 0 12px 8px;
    font-size: 12px;
    color: var(--b-muted);
    line-height: 1.4;
  }
  .items {
    flex: 1;
    overflow: auto;
    padding: 0 8px 12px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 4px;
    border-radius: 8px;
  }
  .item.picked {
    background: var(--b-sel);
  }
  .pick {
    flex: 1;
    min-width: 0;
    min-height: 0;
    height: 44px;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--b-text);
    text-align: left;
    padding: 0 10px;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 8px;
  }
  .sq {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    flex-shrink: 0;
  }
  .nm {
    font-size: 14px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .nm.dark {
    opacity: 0.45;
  }
  .side {
    margin-left: auto;
    font-size: 11px;
    color: var(--b-muted);
    white-space: nowrap;
  }
  .ms {
    min-height: 0;
    width: 34px;
    height: 34px;
    padding: 0;
    border-radius: 6px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-muted);
    font-size: 12px;
    font-weight: 800;
  }
  .ms.solo {
    margin-right: 4px;
  }
  .ms.on {
    background: var(--b-amber);
    color: #1a1200;
    border-color: var(--b-amber);
  }
  .ms.solo.on {
    background: var(--b-blue);
    color: #0b1220;
    border-color: var(--b-blue);
  }
  .flowmain {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 0;
  }
  .titlebar {
    padding: 14px 16px 8px;
    display: flex;
    align-items: flex-end;
    gap: 16px;
    flex-wrap: wrap;
  }
  .titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .titles h1 {
    font-size: 18px;
    font-weight: 600;
  }
  .sub {
    font-size: 12px;
    color: var(--b-muted);
  }
  .grow {
    flex: 1;
  }
  .legend {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--b-muted);
  }
  .sq3 {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .cols {
    display: grid;
    grid-template-columns: minmax(0, 2.3fr) 130px minmax(0, 1.2fr) 150px 170px;
    gap: 10px;
  }
  .cols.head {
    padding: 6px 16px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--b-muted);
  }
  .rows {
    flex: 1;
    overflow: auto;
    padding: 0 16px 16px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .empty {
    padding: 30px;
    color: var(--b-muted);
  }
  .cols.row {
    align-items: center;
    padding: 8px 10px;
    border: 1px solid var(--b-line);
    border-radius: 10px;
    background: var(--b-panel);
    flex-shrink: 0;
  }
  .notsending {
    margin-left: auto;
    font-size: 10px;
    font-style: italic;
    color: var(--b-muted);
    white-space: nowrap;
  }
  /* An idle channel of a control: greyed; its chip is greyed by itself. */
  .cols.row.idle > :not(.chips) {
    opacity: 0.55;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }
  .src {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 8px;
    border-radius: 7px;
    border: 1px solid;
    font-size: 12px;
    max-width: 100%;
    box-sizing: border-box;
  }
  .sname {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .via {
    font-size: 11px;
    color: var(--b-muted);
    white-space: nowrap;
  }
  .bar {
    width: 34px;
    height: 6px;
    border-radius: 3px;
    background: var(--b-line);
    overflow: hidden;
    flex-shrink: 0;
  }
  .bar span {
    display: block;
    height: 100%;
  }
  .val {
    font-size: 11px;
    font-weight: 700;
  }
  .mix {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 6px;
    border-radius: 8px;
    background: var(--b-card);
    border: 1px solid var(--b-line-2);
  }
  .rule {
    font-size: 11px;
    font-weight: 800;
  }
  .rulehint {
    font-size: 10px;
    color: var(--b-muted);
    text-align: center;
    line-height: 1.25;
  }
  .chain {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .dash {
    height: 28px;
    padding: 0 8px;
    display: flex;
    align-items: center;
    border-radius: 6px;
    border: 1px dashed;
    background: #0f1217;
    font-size: 11px;
    font-weight: 700;
    white-space: nowrap;
  }
  .noproc {
    font-size: 11px;
    color: var(--b-dim);
  }
  .masters {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    height: 26px;
    padding: 0 7px;
    display: flex;
    align-items: center;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 700;
    white-space: nowrap;
  }
  .out {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .oname {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    flex: 1;
  }
  .on {
    font-size: 13px;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .oaddr {
    font-size: 11px;
    color: var(--b-muted);
  }
  .meter {
    width: 10px;
    height: 40px;
    border-radius: 3px;
    background: var(--b-line);
    display: flex;
    align-items: flex-end;
    overflow: hidden;
  }
  .meter span {
    display: block;
    width: 100%;
  }
  .ov {
    width: 34px;
    text-align: right;
    font-size: 14px;
    font-weight: 700;
  }
</style>
