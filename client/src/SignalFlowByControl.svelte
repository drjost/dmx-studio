<script lang="ts">
  // Signal flow By control (US-638): one card per control with every output
  // channel it drives now or could drive. The header view switch of
  // SignalFlow.svelte places it and passes what it shows.
  import { fullOnDouble } from "./lib/doubletap";
  import { untrack, type Snippet } from "svelte";
  import FlowHelp from "./components/FlowHelp.svelte";
  import MuteButton from "./components/MuteButton.svelte";
  import { muteOfControl, muteOfEffect } from "./lib/mute";
  import { createHold } from "./lib/hold.svelte";
  import ViewBar, { type PanelToggle, type ViewTabs } from "./components/ViewBar.svelte";
  import { keepSearch, searchText } from "./lib/viewbar";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FlowQuery } from "./protocol/FlowQuery";
  import type { FlowReport } from "./protocol/FlowReport";
  import type { State } from "./protocol/State";
  import type { OpenView } from "./screens/context";
  import "./screens/board.css";
  import { controlCards, scenePlaying, searchCards, type Card, type Filter } from "./lib/bycontrol";
  import {
    buttonState,
    levelMessages,
    levelOf,
    positionMessage,
    isHeld,
    operateButton,
    travelOf,
    normalOf,
  } from "./lib/controls";
  import { watchMessage } from "./lib/mixing";

  let {
    show,
    send,
    report,
    connected,
    open,
    onopenfixture,
    phone = false,
    tabs,
    right = [],
    aside,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    report: FlowReport | undefined;
    connected: boolean;
    /** The phone layout of the view bar; the cards follow the width. */
    phone?: boolean;
    open?: OpenView;
    /** Shows a fixture in By fixture; without it the view is opened with the fixture. */
    onopenfixture?: (fixture: number) => void;
    /** The sub-views of Signal flow and its right panel, for the view bar. */
    tabs?: ViewTabs;
    right?: PanelToggle[];
    aside?: Snippet;
  } = $props();

  // @req FR-1045: every fixture, to find every channel a control is connected to.
  const query: FlowQuery = $derived({ Fixtures: { fixtures: show.fixtures.map((f) => f.id) } });
  const asked = $derived(JSON.stringify(query));
  $effect(() => {
    const wanted = JSON.parse(asked) as FlowQuery;
    if (connected) untrack(() => send(watchMessage(wanted)));
  });
  $effect(() => () => send(watchMessage(null)));
  const current = $derived(report && JSON.stringify(report.query) === asked ? report : undefined);
  const cards = $derived(current ? controlCards(show, current.fixtures) : []);

  // @req FR-1083
  let search = $state(searchText("Signal flow/control"));
  function searchFor(value: string) {
    search = value;
    keepSearch("Signal flow/control", value);
    foldedFound = [];
  }
  let filter: Filter = $state("all");
  // @req FR-1029: the folded cards; a search opens all and folds its own.
  let folded: string[] = $state([]);
  let foldedFound: string[] = $state([]);
  let opened: string[] = $state([]);

  const searching = $derived(search.trim() !== "");
  const shown = $derived(searchCards(cards, search, filter));
  const outputs = $derived(cards.flatMap((c) => c.outputs));
  // @req FR-1601: a connected master counts as driving.
  const masters = $derived(cards.reduce((sum, c) => sum + (c.masters?.length ?? 0), 0));
  const drivingOutputs = $derived(outputs.filter((o) => o.drives).length);
  const filters: { id: Filter; label: string }[] = $derived([
    { id: "all", label: "All outputs" },
    { id: "now", label: `Drives now ${drivingOutputs + masters}` },
    { id: "could", label: `Could drive ${outputs.length - drivingOutputs}` },
  ]);

  const toggled = (list: string[], id: string) =>
    list.includes(id) ? list.filter((x) => x !== id) : [...list, id];

  function fold(id: string) {
    if (searching) foldedFound = toggled(foldedFound, id);
    else folded = toggled(folded, id);
  }
  function foldAll(close: boolean) {
    const ids = close ? cards.map((c) => c.id) : [];
    folded = ids;
    foldedFound = ids;
  }

  function summary(card: Card): string {
    const names = [
      ...card.outputs.filter((o) => o.drives).map((o) => o.name),
      ...(card.masters ?? []),
    ];
    return names.length > 0 ? `Drives now: ${names.join(", ")}` : "Drives nothing right now";
  }

  function openFixture(event: Event, fixture: number) {
    event.preventDefault();
    if (onopenfixture) onopenfixture(fixture);
    else open?.("Signal flow", String(fixture));
  }

  // @req FR-1281: the source of a card of a control or an instance.
  const muteOf = (card: Card) =>
    card.kind === "effect"
      ? muteOfEffect(show, card.source)
      : card.kind === "control"
        ? muteOfControl(show, card.source)
        : undefined;

  // Faders and knobs: the position moved here is held (FR-1506).
  const positions = createHold();

  /** Whether the card is that of a control that is only a master. */
  const pureMaster = (card: Card) => card.outputs.length === 0 && card.masters !== undefined;

  const playing = (card: Card) =>
    card.kind === "effect"
      ? (show.running_effects?.includes(card.source) ?? false)
      : scenePlaying(show, card.source) || card.outputs.some((o) => o.drives);

  /** Whether the card has a level slider: faders and knobs. */
  const slides = (card: Card) =>
    card.control !== undefined && ["Fader", "Knob"].includes(card.control.kind);

  const reported = (card: Card) => Math.round(levelOf(card.control!, show, []) ?? 0);

  function level(card: Card): number {
    return positions.show(card.id, reported(card));
  }

  // @req FR-1045: the messages of the Live page.
  function slide(card: Card, event: Event) {
    const value = Number((event.target as HTMLInputElement).value);
    // The card of this moment answers for the server's position.
    positions.move(card.id, value, () => reported(cards.find((c) => c.id === card.id) ?? card));
    send(positionMessage(card.control!, value));
    levelMessages(card.control!, show, [], value).forEach(send);
  }

  function startOrStop(card: Card) {
    if (card.kind === "effect") {
      send({ type: playing(card) ? "StopEffect" : "StartEffect", name: card.source });
    } else {
      send({ type: "RecallScene", name: card.source });
    }
  }

  // Buttons: a flash button is held, any other is pressed.
  let held: string | undefined = $state();
  function hold(card: Card) {
    if (!isHeld(card.control!) || held) return;
    held = card.id;
    operateButton(card.control!, show, [], true, send);
  }
  function letGo(card: Card) {
    if (held !== card.id) return;
    held = undefined;
    operateButton(card.control!, show, [], false, send);
  }
  function press(card: Card) {
    if (!isHeld(card.control!)) operateButton(card.control!, show, [], true, send);
  }
  function key(card: Card, event: KeyboardEvent, down: boolean) {
    if (event.key !== " " && event.key !== "Enter") return;
    if (down && !event.repeat) hold(card);
    if (!down) letGo(card);
  }
</script>

{#snippet outputFilters()}
  <!-- @req FR-1030 -->
  <div class="outputfilters" role="group" aria-label="Outputs">
    {#each filters as f (f.id)}
      <button
        type="button"
        class={["vb-btn", { on: filter === f.id }]}
        aria-pressed={filter === f.id}
        onclick={() => (filter = f.id)}
      >
        {f.label}
      </button>
    {/each}
  </div>
{/snippet}

{#snippet count()}
  <span class="count" role="status">
    {shown.length === 1 ? "1 control matches" : `${shown.length} controls match`}
  </span>
{/snippet}

{#snippet help()}
  <FlowHelp by="control" />
{/snippet}

<!-- @req FR-1029, FR-1030, FR-1089, FR-1090, FR-1097 -->
<ViewBar
  label="Signal flow"
  {phone}
  {tabs}
  filters={outputFilters}
  search={{
    label: "Search controls and output channels",
    placeholder: "Search control, fixture, channel or address",
    value: search,
    oninput: searchFor,
  }}
  status={searching && current ? count : undefined}
  {help}
  menu={[
    { label: "Collapse all", run: () => foldAll(true) },
    { label: "Expand all", run: () => foldAll(false) },
  ]}
  {right}
/>

<!-- @req FR-1045, FR-1026, FR-1027, FR-1028, FR-1029, FR-1030, FR-1104 -->
<div class="under">
  <div class="bycontrol">
    {#if !current}
      <p class="empty">Loading…</p>
    {:else if cards.length === 0}
      <p class="empty">No control, scene or effect reaches an output channel.</p>
    {:else if shown.length === 0}
      <p class="empty">No control or output channel matches.</p>
    {/if}

    {#each shown as { card, outputs: rows, nameHit, hits } (card.id)}
      {const open = $derived(!(searching ? foldedFound : folded).includes(card.id))}
      {const now = $derived(card.outputs.filter((o) => o.drives).length)}
      {const mute = $derived(muteOf(card))}
      <article class={["card", { found: nameHit, muted: mute?.muted }]} aria-label={card.name}>
        <button
          class="fold"
          aria-expanded={open}
          aria-label={`${open ? "Collapse" : "Show the outputs of"} ${card.name}`}
          onclick={() => fold(card.id)}
        >
          {open ? "▾" : "▸"}
        </button>
        <div class="body">
          <header>
            <div class="who">
              <div class="title">
                <span class="sq" style={`background: ${card.colour}`}></span>
                <h2>{card.name}</h2>
              </div>
              <span class="where">{card.where}</span>
            </div>
            <div class="state">
              <!-- @req FR-1281, FR-1284 -->
              {#if mute}
                <MuteButton
                  name={mute.name}
                  muted={mute.muted}
                  master={mute.master ?? false}
                  onclick={() => send(mute.toggle)}
                />
              {/if}
              {#if card.kind !== "control"}
                {const on = $derived(playing(card))}
                <button
                  class={["switch", { on }]}
                  aria-label={`${on ? "Stop" : "Play"} ${card.name}`}
                  disabled={card.kind === "scene" && on}
                  onclick={() => startOrStop(card)}
                >
                  {on ? "playing" : "stopped"}
                </button>
              {:else if card.control?.kind === "Button"}
                {const status = $derived(buttonState(card.control, show, held === card.id))}
                <button
                  class={["switch", { on: status !== "Go" && status !== "Off" }]}
                  aria-label={`Press ${card.name}`}
                  onclick={() => press(card)}
                  onpointerdown={() => hold(card)}
                  onpointerup={() => letGo(card)}
                  onpointercancel={() => letGo(card)}
                  onkeydown={(e) => key(card, e, true)}
                  onkeyup={(e) => key(card, e, false)}
                >
                  {status}
                </button>
              {:else if pureMaster(card)}
                <span class={["switch", { on: !mute?.muted }]}>master</span>
              {:else}
                {const on = $derived(card.outputs.some((o) => o.sends !== "–"))}
                <span class={["switch", { on }]}>{on ? "on" : "off"}</span>
              {/if}
              {#if slides(card)}
                {const at = $derived(level(card))}
                <input
                  type="range"
                  min="0"
                  max={card.control ? travelOf(card.control) : 100}
                  value={at}
                  aria-label={`Level of ${card.name}`}
                  style={`accent-color: ${card.colour}`}
                  {@attach fullOnDouble(() => normalOf(card.control!))}
                  oninput={(e) => slide(card, e)}
                />
                <span class="mono level">{at}%</span>
              {/if}
            </div>
            <div class="counts">
              {#if !pureMaster(card)}
                <span><b>{card.outputs.length}</b> outputs</span>
                <span class="now"><b>{now}</b> drives now</span>
                <span class="could"><b>{card.outputs.length - now}</b> could drive</span>
              {/if}
              {#if card.masters}
                <span class="now">
                  <b>{card.masters.length}</b>
                  {card.masters.length === 1 ? "master connection" : "master connections"}
                </span>
              {/if}
            </div>
          </header>

          <!-- @req FR-1229 -->
          {#if card.rows}
            <ul class="linkrows" aria-label={`Rows of ${card.name}`}>
              {#each card.rows as line, i (i)}
                <li>{line}</li>
              {/each}
            </ul>
          {/if}

          <!-- @req FR-1601 -->
          {#if card.masters}
            <ul class="linkrows" aria-label={`Masters of ${card.name}`}>
              {#each card.masters as line, i (i)}
                <li>{line}</li>
              {/each}
            </ul>
          {/if}

          {#if !open}
            <div class="summary">{summary(card)}</div>
          {:else if !pureMaster(card)}
            <div class="outputs">
              <!-- @req FR-1104 -->
              <div class="cols head">
                <span></span><span>Output channel · via</span><span>Address</span>
                <span>Status</span><span>Sends</span><span>Output</span>
              </div>
              {#each rows as o (o.key)}
                {const id = $derived(`${card.id}|${o.key}`)}
                {const stacked = $derived(opened.includes(id))}
                <div class={["out", { hit: hits.has(o.key) }]}>
                  <div class="cols">
                    <button
                      class="fold small"
                      aria-expanded={stacked}
                      aria-label={`Show all sources of ${o.name}`}
                      onclick={() => (opened = toggled(opened, id))}
                    >
                      {stacked ? "▾" : "▸"}
                    </button>
                    <span class="name">
                      <span class="oname">{o.name}</span>
                      <span class="via">{o.via}</span>
                    </span>
                    <span class="mono address">{o.label}</span>
                    <span class="status">
                      <span class={["tag", o.drives ? "now" : "could"]}>
                        {o.drives ? "drives now" : "could drive"}
                      </span>
                      <span class="why">{o.reason}</span>
                    </span>
                    <span class="mono sends">{o.sends}</span>
                    <span class="output">
                      <span class="bar">
                        <span style={`width: ${o.meter}%; background: ${o.colour}`}></span>
                      </span>
                      <!-- @req FR-1401 -->
                      <span class="mono figures">
                        <span class="value">{o.value}</span>
                        <span class="dmxsub">{o.dmx}</span>
                      </span>
                    </span>
                  </div>
                  {#if stacked}
                    <div class="stack">
                      <span class="of">
                        All sources of {o.name} · {o.rule} ·
                        <a href="#fixture" onclick={(e) => openFixture(e, o.fixture)}>
                          change order or rule in By fixture
                        </a>
                      </span>
                      <ul>
                        {#each o.sources as x, i (i)}
                          <li
                            class={{ mine: x.mine }}
                            style={`border-color: ${x.counts ? x.colour : "var(--b-line)"}`}
                          >
                            <span class="sq" style={`background: ${x.colour}`}></span>
                            <span class="xname">
                              {x.name}{#if x.via}<span class="via"> · via {x.via}</span>{/if}
                            </span>
                            <span class="mono">{x.level}</span>
                            <span class={["word", { counting: x.counts }]}>{x.state}</span>
                          </li>
                        {/each}
                      </ul>
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </div>
      </article>
    {/each}
  </div>
  {@render aside?.()}
</div>

<style>
  /* @req FR-1284 */
  .card.muted .body .who,
  .card.muted .outputs,
  .card.muted .summary {
    opacity: 0.5;
  }
  .under {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .outputfilters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .outputfilters .on {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .count {
    font-size: 12px;
  }
  .bycontrol {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow: auto;
    padding: 14px 16px 24px;
  }
  .empty {
    margin: 0;
    padding: 14px 16px;
    color: var(--b-muted);
  }
  .card {
    display: grid;
    grid-template-columns: 30px minmax(0, 1fr);
    gap: 14px;
    align-items: start;
    flex-shrink: 0;
    padding: 12px 16px;
    border: 1px solid var(--b-line);
    border-radius: 12px;
    background: var(--b-panel);
  }
  .card.found {
    border-color: var(--b-amber);
  }
  .fold {
    width: 30px;
    min-height: 30px;
    padding: 0;
    border-radius: 6px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-text);
    font-size: 12px;
  }
  .fold.small {
    width: 26px;
    min-height: 26px;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  header {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 280px minmax(0, 1fr);
    gap: 16px;
    align-items: center;
  }
  .who {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .title,
  .state,
  .status,
  .output {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  h2 {
    font-size: 15px;
    font-weight: 700;
  }
  h2,
  .where,
  .summary,
  .oname,
  .via,
  .why {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .where,
  .via {
    font-size: 12px;
    color: var(--b-muted);
  }
  .sq {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    flex-shrink: 0;
  }
  .switch {
    flex: none;
    min-width: 70px;
    min-height: 30px;
    padding: 0 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    border: 1px solid var(--b-line-2);
    background: var(--b-card);
    color: var(--b-muted);
    font-size: 12px;
    box-sizing: border-box;
  }
  .switch.on {
    color: var(--b-green);
    border-color: var(--b-green);
  }
  .state input {
    flex: 1;
    min-width: 0;
  }
  .level {
    width: 40px;
    text-align: right;
    font-size: 13px;
    font-weight: 700;
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
    font-size: 12px;
  }
  .counts span {
    padding: 4px 9px;
    border-radius: 6px;
    border: 1px solid var(--b-line);
    background: var(--b-card);
  }
  .counts .now,
  .tag.now {
    color: var(--b-green);
  }
  .counts .could,
  .tag.could {
    color: var(--b-amber-text);
  }
  .summary {
    font-size: 12px;
    color: var(--b-muted);
  }
  .outputs {
    border: 1px solid var(--b-line);
    border-radius: 10px;
    overflow: hidden;
  }
  .cols {
    display: grid;
    grid-template-columns: 26px minmax(0, 1.2fr) 130px minmax(0, 1.8fr) 48px 130px;
    gap: 12px;
    align-items: center;
    padding: 6px 12px;
  }
  .cols.head {
    text-transform: uppercase;
    font-size: var(--fs-small);
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--b-muted);
  }
  .out {
    border-top: 1px solid var(--b-line);
  }
  .out.hit {
    background: var(--b-sel);
  }
  .name {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .oname {
    font-weight: 600;
  }
  .address,
  .linkrows {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--fs-small);
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .sends {
    font-size: 12px;
    color: var(--b-muted);
  }
  .tag {
    flex: none;
    padding: 3px 8px;
    border-radius: 6px;
    background: var(--b-card);
    font-size: 12px;
    font-weight: 600;
  }
  .why {
    font-size: 12px;
    color: var(--b-muted);
  }
  .bar {
    flex: 1;
    height: 6px;
    border-radius: 3px;
    background: var(--b-line);
    overflow: hidden;
  }
  .figures {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    min-width: 40px;
  }
  .dmxsub {
    font-size: 11px;
    color: var(--b-muted);
  }
  .bar span {
    display: block;
    height: 100%;
  }
  .value {
    width: 34px;
    text-align: right;
    font-size: 13px;
    font-weight: 700;
  }
  .stack {
    margin: 0 12px 10px 50px;
    padding: 8px 10px;
    border-left: 2px solid var(--b-line-2);
    font-size: 12px;
  }
  .of {
    color: var(--b-muted);
  }
  ul {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 3px 6px;
    border: 1px solid;
    border-radius: 6px;
  }
  li.mine {
    font-weight: 800;
  }
  .xname {
    flex: 1;
    min-width: 0;
  }
  .word {
    width: 84px;
    color: var(--b-muted);
  }
  .word.counting {
    color: var(--b-text);
  }

  /* A phone: the header and each output on several lines. */
  @media (max-width: 800px) {
    header {
      grid-template-columns: minmax(0, 1fr);
      gap: 8px;
    }
    .counts {
      justify-content: flex-start;
    }
    .cols.head {
      display: none;
    }
    .cols {
      grid-template-columns: 26px minmax(0, 1fr) auto;
    }
    .status {
      grid-column: 2 / -1;
      flex-wrap: wrap;
    }
    .why {
      white-space: normal;
    }
    .sends {
      grid-column: 2;
    }
    .output {
      width: 110px;
    }
    .stack {
      margin-left: 12px;
    }
  }
</style>
