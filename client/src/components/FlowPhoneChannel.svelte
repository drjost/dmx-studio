<script lang="ts">
  // A channel on a phone: folded to the source that counts, with its rule and
  // the number of further rows; a tap opens the rows, which mute their source (FR-1031,
  // FR-1281).
  import FlowMark from "./FlowMark.svelte";
  import FlowMasters from "./FlowMasters.svelte";
  import FlowSourceRows from "./FlowSourceRows.svelte";
  import { channelSummary, mixRule, sourceRows } from "../lib/flowfixture";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { FlowChannel } from "../protocol/FlowChannel";
  import type { State } from "../protocol/State";

  let {
    show,
    fixture,
    channel,
    name,
    needle = "",
    found = false,
    send,
  }: {
    show: State;
    /** The fixture of the channel. */
    fixture?: number | undefined;
    channel: FlowChannel;
    name: string;
    needle?: string;
    /** Whether a search matches a source, so that the rows are open. */
    found?: boolean;
    send?: (message: ClientMessage) => void;
  } = $props();

  let tapped = $state(false);
  const open = $derived(tapped || found);
  const sum = $derived(channelSummary(show, channel, fixture));
</script>

<!-- @req FR-1031 -->
<div class="phonechannel">
  <div class="line">
    <span class="sq" style:background={sum.colour}></span>
    <span class="who">
      <span class="name"><FlowMark text={sum.name} {needle} /></span>
      <span class="meta">
        {#if sum.via}<FlowMark text={sum.via} {needle} /> ·
        {/if}{mixRule(channel.mix_rule)?.label}
      </span>
    </span>
    <span class="value">{sum.value}</span>
    <button
      type="button"
      aria-expanded={open}
      title={`Sources of ${name}`}
      onclick={() => (tapped = !tapped)}
    >
      {sum.further > 0 ? `+${sum.further} more` : "show"}
    </button>
  </div>
  <!-- @req US-895: the masters, read-only. -->
  <FlowMasters {show} {channel} {needle} attribute={channel.attribute} />
  {#if open}
    <FlowSourceRows rows={sourceRows(show, channel, fixture)} {needle} {send} />
  {/if}
</div>

<style>
  .phonechannel {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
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
    display: flex;
    flex-direction: column;
  }
  .name {
    font-weight: 600;
  }
  .meta {
    font-size: 11px;
    color: var(--muted);
  }
  .value {
    font-family: var(--mono);
    font-size: 13px;
  }
  button {
    min-height: 44px;
    border: 0;
    background: transparent;
    color: var(--accent-text);
    font-size: 12px;
    white-space: nowrap;
  }
</style>
