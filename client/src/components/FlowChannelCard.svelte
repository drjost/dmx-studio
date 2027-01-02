<script lang="ts">
  // One output channel of a fixture: fold and order in the first column, the
  // sources, the mix rule, processing, masters and the DMX output (FR-1016
  // to FR-1018, FR-1020).
  import FlowMark from "./FlowMark.svelte";
  import FlowMasters from "./FlowMasters.svelte";
  import FlowSourceRows from "./FlowSourceRows.svelte";
  import { flowChain, flowMasters, flowOutput } from "../lib/flowboard";
  import {
    MIX_RULES,
    channelAddress,
    channelSummary,
    channelTitle,
    channelTypeName,
    mixRule,
    moveSourceMessage,
    sourceRows,
    type ChannelHit,
  } from "../lib/flowfixture";
  import { takesMasters } from "../lib/masters";
  import { groupChannelLabel, isVirtual } from "../lib/mixing";
  import type { ChannelRule } from "../protocol/ChannelRule";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { FixtureState } from "../protocol/FixtureState";
  import type { FlowChannel } from "../protocol/FlowChannel";
  import type { State } from "../protocol/State";

  let {
    show,
    send,
    fixture,
    channel,
    folded,
    onfold,
    onmove,
    ondraghandle,
    ondropcard,
    place,
    count,
    needle = "",
    hit,
    ondefaults,
    onaddmaster,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    fixture: FixtureState;
    channel: FlowChannel;
    folded: boolean;
    onfold: () => void;
    /** Moves this channel to the place `to` among the channels of the type. */
    onmove: (to: number) => void;
    ondraghandle: () => void;
    ondropcard: () => void;
    place: number;
    count: number;
    needle?: string;
    hit: ChannelHit | undefined;
    ondefaults: () => void;
    /** Opens the chooser of a master for this channel. */
    onaddmaster: () => void;
  } = $props();

  let addButton: HTMLButtonElement | undefined = $state();

  const name = $derived(channelTitle(show, fixture.id, channel.attribute));
  const label = $derived(`${fixture.name} · ${name}`);
  const rows = $derived(sourceRows(show, channel, fixture.id));
  const sum = $derived(channelSummary(show, channel, fixture.id));
  const open = $derived(!folded || (hit?.source ?? false));
  const out = $derived(flowOutput(channel));
  const chain = $derived(flowChain(channel, false, (g, n) => groupChannelLabel(show, g, n)));
  // Connected inputs have rows of their own; the rest are chips.
  const masters = $derived(
    flowMasters({ ...channel, masters: channel.masters.filter((m) => m.kind !== "Input") }),
  );
  const connected = $derived(channel.masters.some((m) => m.kind === "Input"));

  // @req FR-1043
  function moveSource(from: number, to: number) {
    const message = moveSourceMessage(fixture.id, channel.attribute, rows, from, to);
    if (message) send(message);
  }

  // @req FR-1038
  function setRule(rule: ChannelRule | null) {
    send({ type: "SetChannelRule", fixture: fixture.id, attribute: channel.attribute, rule });
  }
</script>

<!-- @req FR-1016, FR-1017 -->
<section
  class={["channel", { found: hit !== undefined }]}
  aria-label={label}
  ondragover={(e) => e.preventDefault()}
  ondrop={(e) => {
    e.preventDefault();
    ondropcard();
  }}
>
  <div class="first">
    <!-- @req FR-1018 -->
    <button
      type="button"
      class="fold"
      aria-expanded={open}
      aria-label={open ? `Collapse ${label}` : `Show all sources of ${label}`}
      onclick={onfold}
    >
      {open ? "▾" : "▸"}
    </button>
    <!-- @req FR-1020, FR-1608: a virtual Intensity always stands first. -->
    {#if !isVirtual(channel)}
      <span
        class="handle"
        title="Drag to reorder channels"
        aria-hidden="true"
        draggable="true"
        ondragstart={(e) => {
          e.dataTransfer?.setData("text/plain", label);
          ondraghandle();
        }}
      >
        ⠿
      </span>
      <button
        type="button"
        class="step"
        aria-label={`Move ${name} up`}
        disabled={place === 0}
        onclick={() => onmove(place - 1)}
      >
        ▲
      </button>
      <button
        type="button"
        class="step"
        aria-label={`Move ${name} down`}
        disabled={place === count - 1}
        onclick={() => onmove(place + 1)}
      >
        ▼
      </button>
    {/if}
  </div>

  <div class="sources">
    {#if open}
      <FlowSourceRows {rows} {needle} onmove={moveSource} {send} />
    {:else}
      <!-- @req FR-1018 -->
      <div class="summary">
        <span class="sq" style:background={sum.colour}></span>
        <span class="who">
          <strong><FlowMark text={sum.name} {needle} /></strong>
          <span class="meta">{[sum.kind, sum.via].filter(Boolean).join(" · ")}</span>
        </span>
        <span class="mono">{sum.value}</span>
        <button type="button" class="more" onclick={onfold}>
          {sum.further > 0 ? `+${sum.further} more` : "show"}
        </button>
      </div>
    {/if}
  </div>

  <!-- @req FR-375, FR-1017, FR-1038, FR-1039 -->
  <div class="rule">
    <select
      aria-label={`Mix rule of ${label}`}
      value={channel.mix_rule}
      onchange={(e) => setRule(e.currentTarget.value as ChannelRule)}
    >
      {#each MIX_RULES as r (r.id)}<option value={r.id}>{r.label}</option>{/each}
    </select>
    <span class="meta">{mixRule(channel.mix_rule)?.why}</span>
    {#if channel.default_rule}
      <span class="meta">
        Default for {channelTypeName(channel.channel_type)} ·
        <button type="button" class="link" onclick={ondefaults}>Mix defaults</button>
      </span>
    {:else}
      <span class="meta">Set on this channel</span>
      <button type="button" class="action" onclick={() => setRule(null)}>Back to default</button>
    {/if}
    <button
      type="button"
      class="action"
      onclick={() =>
        send({ type: "ApplyRuleToType", fixture: fixture.id, attribute: channel.attribute })}
    >
      Apply to all {fixture.type_name} · {name}
    </button>
  </div>

  <!-- @req FR-1585 -->
  <div class="after">
    <div class="chain">
      {#each chain as d (d.name)}
        <span class="dash" style:border-color={d.border} style:color={d.fg} title={d.title}>
          {d.name}
        </span>
      {:else}
        <span class="meta">no processing</span>
      {/each}
    </div>
    <div class="chain">
      <FlowMasters
        {show}
        {channel}
        {needle}
        {send}
        attribute={channel.attribute}
        onremoved={() => addButton?.focus()}
      />
      {#each masters as m (m.name)}
        <span class="chip" style:background={m.bg} style:color={m.fg}>{m.name}</span>
      {:else}
        {#if !connected && !takesMasters(channel.attribute)}
          <span class="meta">none</span>
        {/if}
      {/each}
      <!-- @req FR-1598 -->
      {#if takesMasters(channel.attribute)}
        <button
          type="button"
          class="addmaster"
          aria-label={`Add a master to ${label}`}
          bind:this={addButton}
          onclick={onaddmaster}
        >
          + Add
        </button>
      {/if}
    </div>
  </div>

  <!-- @req FR-377, NFR-044 -->
  <div class="out">
    <div class="oname">
      <strong><FlowMark text={name} {needle} />{out.wide ? " 16-bit" : ""}</strong>
      <span class="mono meta">
        <FlowMark text={channelAddress(fixture, channel)} whole={hit?.address ?? false} />
      </span>
    </div>
    <div class="meter">
      <span style:height={`${out.meter}%`} style:background={out.colour}></span>
    </div>
    <!-- @req FR-1400 -->
    <span class="mono level">
      <span class="value">{out.value}</span>
      <span class="dmxsub">{out.dmx}</span>
    </span>
  </div>
</section>

<style>
  .channel {
    display: grid;
    grid-template-columns: var(--flow-columns);
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface-2);
    align-items: start;
  }
  .channel.found {
    border-color: var(--warn);
  }
  .first {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }
  .fold {
    min-height: 0;
    width: 26px;
    height: 26px;
    padding: 0;
    border-radius: 6px;
  }
  .handle {
    cursor: grab;
    color: var(--faint);
  }
  .step {
    min-height: 0;
    width: 22px;
    height: 16px;
    padding: 0;
    font-size: 8px;
    border-radius: 4px;
  }
  .step:disabled {
    opacity: var(--dim-disabled);
  }
  .sources,
  .out {
    min-width: 0;
  }
  .summary {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 8px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
  }
  .sq {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 2px;
  }
  .who {
    flex: 1;
    min-width: 0;
  }
  .more,
  .link {
    min-height: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--accent-text);
    font-size: 12px;
    white-space: nowrap;
  }
  .meta {
    font-size: 11px;
    color: var(--muted);
    line-height: 1.35;
  }
  .rule {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    min-width: 0;
  }
  .rule select {
    width: 100%;
    font-weight: 600;
    font-size: 13px;
  }
  .action {
    min-height: 0;
    padding: 3px 8px;
    border-radius: 6px;
    font-size: 11px;
    text-align: left;
  }
  .after {
    display: contents;
  }
  .chain {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    min-width: 0;
  }
  .addmaster {
    width: 100%;
    min-height: 30px;
    border: 1px dashed var(--control-line);
    border-radius: 8px;
    background: transparent;
    color: var(--accent-text);
    font-size: 12px;
    font-weight: 600;
  }
  /* @req NFR-057 */
  @media (pointer: coarse) {
    .addmaster {
      min-height: var(--touch);
    }
  }
  .dash {
    padding: 3px 7px;
    border-radius: 6px;
    border: 1px dashed;
    font-size: 11px;
    font-weight: 700;
  }
  .chip {
    padding: 4px 7px;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 700;
  }
  .out {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .oname {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .meter {
    width: 8px;
    height: 40px;
    border-radius: 4px;
    background: var(--line);
    display: flex;
    align-items: flex-end;
    overflow: hidden;
  }
  .meter span {
    display: block;
    width: 100%;
  }
  .level {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    min-width: 40px;
  }
  .value {
    font-size: 14px;
    font-weight: 700;
  }
  .dmxsub {
    font-size: 11px;
    color: var(--muted);
  }
  /* The widths of SignalFlowByFixture: first Processing and Masters share a
     column, then the sources take a line of their own. */
  @container flow (width < 1130px) {
    .after {
      display: flex;
      flex-direction: column;
      gap: 8px;
      min-width: 0;
    }
  }
  @container flow (width < 926px) {
    .first {
      grid-row: span 2;
    }
    .sources {
      grid-column: 2 / -1;
    }
  }
</style>
