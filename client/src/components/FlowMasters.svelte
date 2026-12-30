<script lang="ts">
  // The inputs that are masters of one output channel: name, what it is
  // connected for, present value and, where it can be changed, × (US-894).
  import { percentText } from "../lib/format";
  import { removeMasterMessage } from "../lib/masters";
  import { masterInputName } from "../lib/mixing";
  import type { Attribute } from "../protocol/Attribute";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { FlowChannel } from "../protocol/FlowChannel";
  import type { State } from "../protocol/State";

  let {
    show,
    attribute,
    channel,
    send,
  }: {
    show: State;
    attribute: Attribute;
    channel: FlowChannel;
    /** Without it the masters are read-only, as on a phone. */
    send?: (message: ClientMessage) => void;
  } = $props();

  const OFF = { Muted: "muted", Released: "released", NotRunning: "not running" } as const;
  const inputs = $derived(channel.masters.flatMap((m) => (m.kind === "Input" ? [m] : [])));
</script>

<!-- @req US-895, FR-1596, FR-1602 -->
{#each inputs as m (JSON.stringify([m.input, m.target]))}
  {const name = $derived(masterInputName(show, m.input))}
  <div class={["master", { low: !m.off && m.percent < 100, idle: !!m.off }]}>
    <span class="who">
      {name}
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
        title="Remove"
        onclick={() => send(removeMasterMessage({ input: m.input, target: m.target, attribute }))}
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
