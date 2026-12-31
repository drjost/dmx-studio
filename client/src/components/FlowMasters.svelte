<script lang="ts">
  // The inputs that are masters of one output channel: name, what it is
  // connected for, present value and, where it can be changed, × (US-894).
  import FlowMark from "./FlowMark.svelte";
  import { inputControlNames } from "../lib/controlname";
  import { SOURCE_COLOURS } from "../lib/flowboard";
  import { percentText } from "../lib/format";
  import { removeMasterMessage, removeTitle } from "../lib/masters";
  import { masterInputName } from "../lib/mixing";
  import type { Attribute } from "../protocol/Attribute";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { FlowChannel } from "../protocol/FlowChannel";
  import type { State } from "../protocol/State";

  let {
    show,
    attribute,
    channel,
    needle = "",
    send,
    onremoved,
  }: {
    show: State;
    attribute: Attribute;
    channel: FlowChannel;
    needle?: string;
    /** Without it the masters are read-only, as on a phone. */
    send?: (message: ClientMessage) => void;
    /** Called after ×, whose button goes away, to take the focus. */
    onremoved?: () => void;
  } = $props();

  const OFF = { Muted: "muted", Released: "released", NotRunning: "not running" } as const;
  // @req FR-1596
  const COLOURS = {
    Control: SOURCE_COLOURS.control,
    GroupChannel: SOURCE_COLOURS.groupChannel,
    Output: SOURCE_COLOURS.effect,
  };
  const named = $derived(inputControlNames(show));
  const inputs = $derived(channel.masters.flatMap((m) => (m.kind === "Input" ? [m] : [])));
</script>

<!-- @req US-895, FR-1596, FR-1602 -->
{#each inputs as m (JSON.stringify([m.input, m.target]))}
  {const name = $derived(masterInputName(show, m.input, named))}
  <div class={["master", { low: !m.off && m.percent < 100, idle: !!m.off }]}>
    <span class="sq" style:background={COLOURS[m.input.from]}></span>
    <span class="who">
      <FlowMark text={name} {needle} />
      <small>
        {m.target.type === "Group" ? m.target.group : "this channel"}{m.off
          ? ` · ${OFF[m.off]}`
          : ""}
      </small>
    </span>
    <b class="mono">{percentText(m.percent)}</b>
    {#if send}
      <!-- @req FR-1600 -->
      <button
        type="button"
        aria-label={`Remove master ${name}`}
        title={removeTitle(show, m.target)}
        onclick={() => {
          send(removeMasterMessage({ input: m.input, target: m.target, attribute }));
          onremoved?.();
        }}
      >
        ×
      </button>
    {/if}
  </div>
{/each}

<style>
  .master {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    box-sizing: border-box;
    padding: 4px 4px 4px 8px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--bg);
    font-size: 12px;
  }
  .master.low {
    border-color: var(--warn);
  }
  .master.low b {
    color: var(--warn-text);
  }
  .master.idle {
    color: var(--muted);
  }
  .sq {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
  .who {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    line-height: 1.25;
  }
  small {
    display: block;
    font-size: 11px;
    color: var(--muted);
  }
  button {
    position: relative;
    min-height: 24px;
    min-width: 22px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 15px;
  }
  /* @req NFR-057: a finger reaches beyond the small button. */
  @media (pointer: coarse) {
    button::after {
      content: "";
      position: absolute;
      inset: -11px;
    }
  }
</style>
