<script lang="ts">
  // Signal flow By fixture: one collapsible card per patched fixture with its
  // channel cards, folding, channel order and search (US-636, US-637). On a
  // phone the channels are folded and read-only (FR-1031).
  import type { Snippet } from "svelte";
  import FlowChannelCard from "./components/FlowChannelCard.svelte";
  import FlowMark from "./components/FlowMark.svelte";
  import FlowHelp from "./components/FlowHelp.svelte";
  import MasterChooser from "./components/MasterChooser.svelte";
  import FlowPhoneChannel from "./components/FlowPhoneChannel.svelte";
  import ViewBar, { type PanelToggle, type ViewTabs } from "./components/ViewBar.svelte";
  import { keepSearch, searchText } from "./lib/viewbar";
  import {
    addressRange,
    channelAddress,
    channelOrderMessage,
    channelTitle,
    fixtureSummary,
    hiddenLine,
    hidesUnassigned,
    isAssigned,
    orderedChannels,
    searchFlow,
    searchNeedle,
    storeHidesUnassigned,
  } from "./lib/flowfixture";
  import {
    fixtureDarkness,
    isMuted,
    isSoloed,
    isVirtual,
    masterLabel,
    muteMessage,
    soloMessage,
    watchMessage,
  } from "./lib/mixing";
  import type { Attribute } from "./protocol/Attribute";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FixtureState } from "./protocol/FixtureState";
  import type { FlowChannel } from "./protocol/FlowChannel";
  import type { FlowQuery } from "./protocol/FlowQuery";
  import type { FlowReport } from "./protocol/FlowReport";
  import type { MuteTarget } from "./protocol/MuteTarget";
  import type { State } from "./protocol/State";
  import type { OpenView } from "./screens/context";

  let {
    show,
    send,
    report,
    connected,
    phone = false,
    initial = null,
    open = () => {},
    tabs,
    right = [],
    aside,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    report: FlowReport | undefined;
    connected: boolean;
    phone?: boolean;
    /** The fixture to scroll to, e.g. from a tile of a display (FR-910). */
    initial?: number | null;
    open?: OpenView;
    /** The sub-views of Signal flow and its right panel, for the view bar. */
    tabs?: ViewTabs;
    right?: PanelToggle[];
    aside?: Snippet;
  } = $props();

  // Every fixture is watched: folded cards name values too.
  const query: FlowQuery | null = $derived(
    show.fixtures.length === 0 ? null : { Fixtures: { fixtures: show.fixtures.map((f) => f.id) } },
  );
  // The text, so that a new show with the same fixtures asks nothing again.
  const asked = $derived(JSON.stringify(query));

  // @req FR-374, FR-1032
  $effect(() => {
    const text = asked;
    if (!connected) return;
    send(watchMessage(JSON.parse(text) as FlowQuery | null));
  });
  $effect(() => () => send(watchMessage(null)));

  const flows = $derived(
    report && JSON.stringify(report.query) === asked ? report.fixtures : undefined,
  );

  // @req FR-1046
  let hideUnassigned = $state(hidesUnassigned(localStorage));
  const listed = (channels: FlowChannel[]) =>
    hideUnassigned ? channels.filter(isAssigned) : channels;

  // @req FR-1083
  let text = $state(searchText("Signal flow/fixture"));
  function searchFor(value: string) {
    text = value;
    keepSearch("Signal flow/fixture", value);
  }
  const needle = $derived(searchNeedle(text));
  const searched = $derived((flows ?? []).map((f) => ({ ...f, channels: listed(f.channels) })));
  const hits = $derived(needle ? searchFlow(show, searched, text) : undefined);
  const fixtures = $derived(show.fixtures.filter((f) => !hits || hits.has(f.id)));

  /** The folded fixtures by id, and the folded channels as "id:attribute". */
  let folded: Record<number, boolean> = $state({});
  let foldedChannels: Record<string, boolean> = $state({});

  // @req FR-1019
  function foldAll(fold: boolean) {
    folded = Object.fromEntries(show.fixtures.map((f) => [f.id, fold]));
  }

  const channelsOf = (fixture: FixtureState): FlowChannel[] =>
    orderedChannels(show, fixture, flows?.find((f) => f.fixture === fixture.id)?.channels ?? []);

  // @req FR-1020
  function moveChannel(fixture: FixtureState, attribute: Attribute, to: number) {
    // @req FR-1608: a virtual Intensity has no place in the order.
    const all = channelsOf(fixture).filter((c) => !isVirtual(c));
    const order = all.map((c) => c.attribute);
    const from = order.indexOf(attribute);
    // `to` is a place among the shown channels; hidden ones keep theirs.
    const target = listed(all)[to]?.attribute;
    if (!target) return;
    const message = channelOrderMessage(
      show,
      fixture.type_name,
      order,
      from,
      order.indexOf(target),
    );
    if (message) send(message);
  }

  // @req US-894, FR-1596: the channel a master is being chosen for.
  let adding: { fixture: number; attribute: Attribute } | null = $state(null);
  const addingTo = $derived(show.fixtures.find((f) => f.id === adding?.fixture));
  // A fixture that has gone closes the chooser for good.
  $effect(() => {
    if (adding && !addingTo) adding = null;
  });
  const reported = $derived(
    (flows ?? []).flatMap((f) => f.channels.map((channel) => ({ fixture: f.fixture, channel }))),
  );

  let dragged: { fixture: number; attribute: Attribute } | null = null;

  function dropOn(fixture: FixtureState, to: number) {
    if (dragged?.fixture === fixture.id) moveChannel(fixture, dragged.attribute, to);
    dragged = null;
  }

  const groupOf = (id: number) =>
    show.groups.find((g) => g.fixtures.includes(id))?.name ?? "no group";
  const target = (id: number): MuteTarget => ({ kind: "Fixture", id });
  // @req FR-910, FR-1032: attachments rerun as State replaces fixture objects.
  let scrolledInitial: number | null = null;
</script>

{#snippet filters()}
  <!-- @req FR-1046 -->
  <label class="option">
    <input
      type="checkbox"
      bind:checked={hideUnassigned}
      onchange={() => storeHidesUnassigned(localStorage, hideUnassigned)}
    />
    Hide channels without a source
  </label>
{/snippet}

{#snippet count()}
  <span class="count" role="status">
    {hits?.size === 1 ? "1 fixture matches" : `${hits?.size} fixtures match`}
  </span>
{/snippet}

{#snippet help()}
  <FlowHelp by="fixture" />
{/snippet}

<!-- @req FR-1019, FR-1021, FR-1089, FR-1090, FR-1097 -->
<ViewBar
  label="Signal flow"
  {phone}
  {tabs}
  {filters}
  search={{
    label: "Search fixtures, channels, sources, channel number or DMX address",
    placeholder: "Search fixture, channel, source or address",
    value: text,
    oninput: searchFor,
  }}
  status={hits ? count : undefined}
  {help}
  menu={[
    { label: "Collapse all", run: () => foldAll(true) },
    { label: "Expand all", run: () => foldAll(false) },
  ]}
  {right}
/>

<div class="under">
  <div class={["cards", { phone }]}>
    {#each fixtures as f (f.id)}
      {const hit = $derived(hits?.get(f.id))}
      {const every = $derived(channelsOf(f))}
      {const channels = $derived(listed(every))}
      {const fixed = $derived(channels.filter(isVirtual).length)}
      {const hidden = $derived(every.length - channels.length)}
      {const bare = $derived(hidden > 0 && channels.length === 0)}
      {const isOpen = $derived(!bare && ((hit?.channels.size ?? 0) > 0 || !folded[f.id]))}
      {const dark = $derived(fixtureDarkness(show, f.id))}
      <!-- @req FR-1032 -->
      <article
        aria-label={f.name}
        {@attach (element) => {
          if (f.id === initial && scrolledInitial !== initial) {
            scrolledInitial = initial;
            element.scrollIntoView?.({ block: "start" });
          }
        }}
      >
        <header>
          <button
            type="button"
            class="fold"
            aria-expanded={isOpen}
            aria-label={isOpen ? `Collapse ${f.name}` : `Show the channels of ${f.name}`}
            disabled={bare}
            onclick={() => (folded[f.id] = isOpen)}
          >
            {isOpen ? "▾" : "▸"}
          </button>
          <!-- @req FR-370 -->
          <strong class={{ dark: dark !== null }}><FlowMark text={f.name} {needle} /></strong>
          <span class="where">{f.type_name} · {groupOf(f.id)} · {addressRange(f)}</span>
          {#if dark}<span class="darkness">{dark}</span>{/if}
          <span class="grow"></span>
          <span class="where">
            {f.channels.length === 1 ? "1 channel" : `${f.channels.length} channels`}
          </span>
          <!-- @req FR-366, FR-1609 -->
          <button
            type="button"
            class={["ms", "mute-toggle", { on: isMuted(show, target(f.id)) }]}
            aria-pressed={isMuted(show, target(f.id))}
            aria-label={`Mute ${f.name}`}
            title={isMuted(show, target(f.id))
              ? "Muted: press to unmute"
              : "Mute: no light from this fixture (programming stays)"}
            onclick={() => send(muteMessage(target(f.id), !isMuted(show, target(f.id))))}
          >
            M
          </button>
          <button
            type="button"
            class={["ms", "solo-toggle", { on: isSoloed(show, target(f.id)) }]}
            aria-pressed={isSoloed(show, target(f.id))}
            aria-label={`Solo ${f.name}`}
            title="Solo: only soloed groups and fixtures give light"
            onclick={() => send(soloMessage(target(f.id), !isSoloed(show, target(f.id))))}
          >
            S
          </button>
        </header>
        {#if !flows}
          <p class="where">Loading…</p>
        {:else if bare}
          <p class="summaryline">{hiddenLine(hidden)}</p>
        {:else if !isOpen}
          <p class="summaryline">
            {fixtureSummary(show, f.id, channels)}{hidden ? ` · ${hiddenLine(hidden)}` : ""}
          </p>
        {:else}
          {#if !phone}
            <!-- @req FR-1104, FR-1402 -->
            <div class="columns" aria-hidden="true">
              <span></span><span>Sources · top = higher priority</span><span>Mix rule</span>
              <span class="after"><span>Processing</span><span>Masters</span></span>
              <span>Output</span>
            </div>
          {/if}
          {#each channels as c, place (c.attribute)}
            {#if !hit || hit.shown.has(c.attribute)}
              {#if phone}
                {const name = $derived(channelTitle(show, f.id, c.attribute))}
                <!-- @req FR-1031 -->
                <section class="phonecard" aria-label={`${f.name} · ${name}`}>
                  <!-- @req FR-1608 -->
                  <h3>
                    <FlowMark text={name} {needle} />
                    {#if isVirtual(c)}<span class="where">{channelAddress(f, c)}</span>{/if}
                  </h3>
                  <FlowPhoneChannel
                    {show}
                    fixture={f.id}
                    {send}
                    channel={c}
                    {name}
                    {needle}
                    found={hit?.channels.get(c.attribute)?.source ?? false}
                  />
                  {#each c.masters.filter((m) => m.kind === "Intensity") as m (m.kind)}
                    <span class="where">{masterLabel(m)}</span>
                  {/each}
                </section>
              {:else}
                <FlowChannelCard
                  {show}
                  {send}
                  fixture={f}
                  channel={c}
                  place={place - fixed}
                  count={channels.length - fixed}
                  {needle}
                  hit={hit?.channels.get(c.attribute)}
                  folded={foldedChannels[`${f.id}:${c.attribute}`] ?? false}
                  onfold={() => {
                    const key = `${f.id}:${c.attribute}`;
                    foldedChannels[key] = !foldedChannels[key];
                  }}
                  onmove={(to) => moveChannel(f, c.attribute, to)}
                  ondraghandle={() => (dragged = { fixture: f.id, attribute: c.attribute })}
                  ondropcard={() => dropOn(f, place - fixed)}
                  ondefaults={() => open("Settings", "Mix")}
                  onaddmaster={() => (adding = { fixture: f.id, attribute: c.attribute })}
                />
              {/if}
            {/if}
          {/each}
          {#if hidden}
            <p class="summaryline">{hiddenLine(hidden)}</p>
          {/if}
        {/if}
      </article>
    {:else}
      <p class="where">
        <!-- @req FR-1022 -->
        {hits
          ? `No fixture, channel or source matches “${text.trim()}”`
          : "No fixtures yet. Add them under Setup."}
      </p>
    {/each}
  </div>
  {@render aside?.()}
</div>

{#if adding && addingTo && !phone}
  <MasterChooser
    {show}
    {send}
    fixture={addingTo}
    attribute={adding.attribute}
    name={channelTitle(show, adding.fixture, adding.attribute)}
    channels={reported}
    onclose={() => (adding = null)}
  />
{/if}

<style>
  .under {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .option {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }
  .count,
  .where {
    font-size: 12px;
    color: var(--muted);
  }
  .grow {
    flex: 1;
  }
  .cards {
    /* A source row needs 297 px and 80 px for its name. */
    --flow-columns: 26px minmax(380px, 1fr) 170px 100px 190px 152px;
    container: flow / inline-size;
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: auto;
    padding: 14px 16px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  article {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface);
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .dark {
    opacity: var(--dim-muted);
  }
  .darkness {
    font-size: 11px;
    color: var(--warn-text);
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--warn-bg);
  }
  .fold {
    min-height: 0;
    width: 28px;
    height: 28px;
    padding: 0;
    border-radius: 6px;
  }
  .ms {
    min-height: 0;
    width: 34px;
    height: 30px;
    padding: 0;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 800;
  }
  .summaryline {
    margin: 0;
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .phone .summaryline {
    white-space: normal;
  }
  .columns {
    text-transform: uppercase;
    display: grid;
    grid-template-columns: var(--flow-columns);
    gap: 12px;
    padding: 0 13px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--muted);
  }
  .after {
    display: contents;
  }
  /* Narrower than the six columns need: Processing and Masters below each other. */
  @container flow (width < 1130px) {
    article {
      --flow-columns: 26px minmax(380px, 1fr) minmax(140px, 170px) minmax(160px, 190px)
        minmax(120px, 152px);
    }
    .after {
      display: flex;
      flex-wrap: wrap;
      gap: 0 6px;
    }
    .after > :last-child::before {
      content: "· ";
    }
  }
  /* Beside a wide side panel: the sources on a line of their own. */
  @container flow (width < 926px) {
    article {
      --flow-columns: 26px minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1fr);
    }
    .columns > :nth-child(2) {
      grid-column: 2 / -1;
    }
    .columns > :nth-child(3) {
      grid-column: 2;
    }
  }
  .phonecard {
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface-2);
  }
  .phonecard h3 {
    font-size: 13px;
  }
</style>
