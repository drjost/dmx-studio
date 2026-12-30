<script lang="ts">
  // The chooser behind "+ Add" under MASTERS: what the master dims (the group
  // or this fixture) and which input it is, with its present value (US-894).
  import { untrack } from "svelte";
  import { SOURCE_COLOURS } from "../lib/flowboard";
  import { addMasterMessages, firstTarget, masterChoices, masterGroups } from "../lib/masters";
  import { percentText } from "../lib/format";
  import { valueWatch } from "../lib/valuewatch";
  import type { Attribute } from "../protocol/Attribute";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { FixtureState } from "../protocol/FixtureState";
  import type { FlowChannel } from "../protocol/FlowChannel";
  import type { MasterInput } from "../protocol/MasterInput";
  import type { MasterTarget } from "../protocol/MasterTarget";
  import type { State } from "../protocol/State";
  import type { ValuesReport } from "../protocol/ValuesReport";
  import type { WatchedOutput } from "../protocol/WatchedOutput";

  let {
    show,
    send,
    fixture,
    attribute,
    name,
    channels,
    onclose,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    fixture: FixtureState;
    attribute: Attribute;
    /** What the channel is called. */
    name: string;
    channels: { fixture: number; channel: FlowChannel }[];
    onclose: () => void;
  } = $props();

  // @req FR-1599
  let target: MasterTarget = $state(untrack(() => firstTarget(show, fixture.id)));
  const scopes: { text: string; target: MasterTarget }[] = $derived([
    ...masterGroups(show, fixture.id).map((g) => ({
      text: `${g.name} · all ${g.fixtures.length}`,
      target: { type: "Group" as const, group: g.name },
    })),
    { text: `Only ${fixture.name}`, target: { type: "Fixture" as const, fixture: fixture.id } },
  ]);

  // @req FR-1602: the values of effect outputs come from the value watch.
  const wanted = $derived(
    JSON.stringify(
      (show.effects?.instances ?? []).flatMap((i) =>
        (show.effects?.definitions?.find((d) => d.name === i.definition)?.outputs ?? []).map(
          (o): WatchedOutput => ({ instance: i.name, output: o.name }),
        ),
      ),
    ),
  );
  let values = $state.raw<ValuesReport>();
  $effect(() => valueWatch.listen((report) => (values = report)));
  $effect(() => {
    const outputs = JSON.parse(wanted) as WatchedOutput[];
    if (outputs.length === 0) return;
    return valueWatch.need(send, { outputs });
  });

  const choices = $derived(
    masterChoices(show, fixture.id, attribute, {
      target,
      channels,
      outputs: values?.outputs ?? [],
    }),
  );
  const colours = {
    control: SOURCE_COLOURS.control,
    groupChannel: SOURCE_COLOURS.groupChannel,
    effect: SOURCE_COLOURS.effect,
  };

  function choose(input: MasterInput) {
    for (const message of addMasterMessages(input, target, attribute)) send(message);
    onclose();
  }

  let box: HTMLElement | undefined = $state();

  // Focus moves into the chooser and back to where it came from.
  function opened(node: HTMLElement) {
    const before = document.activeElement as HTMLElement | null;
    node.focus();
    return () => before?.focus();
  }

  // @req NFR-057: Escape closes, Tab stays inside.
  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.stopPropagation();
      onclose();
    } else if (event.key === "Tab" && box) {
      const items = [...box.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
      const at = items.indexOf(document.activeElement as HTMLButtonElement);
      const next = at + (event.shiftKey ? -1 : 1);
      if (at >= 0 && next >= 0 && next < items.length) return;
      event.preventDefault();
      items.at(event.shiftKey ? -1 : 0)?.focus();
    }
  }
</script>

<svelte:window onkeydowncapture={keydown} />

<div class="backdrop" role="presentation" onclick={onclose}></div>
<!-- @req US-894, FR-1596, FR-1599 -->
<div
  class="chooser"
  role="dialog"
  aria-modal="true"
  aria-label={`Add a master to ${name}`}
  tabindex="-1"
  bind:this={box}
  {@attach opened}
>
  <header>
    <h3>Add a master to {name}</h3>
    <button type="button" class="close" aria-label="Close" onclick={onclose}>×</button>
  </header>
  <span class="caption">Dims</span>
  <div class="scopes" role="group" aria-label="Dims">
    {#each scopes as s (s.text)}
      {const on = $derived(JSON.stringify(s.target) === JSON.stringify(target))}
      <button type="button" class={{ on }} aria-pressed={on} onclick={() => (target = s.target)}>
        {s.text}
      </button>
    {/each}
  </div>
  <span class="caption">Input</span>
  <ul>
    {#each choices as c (JSON.stringify(c.input))}
      <li>
        <button
          type="button"
          class="choice"
          disabled={c.disabled !== undefined}
          onclick={() => choose(c.input)}
        >
          <span class="sq" style:background={colours[c.kind]}></span>
          <span class="what">
            {c.label}
            <small>{c.disabled ?? `${c.detail}${c.off ? `, ${c.off}` : ""}`}</small>
          </span>
          <b class="mono">{c.unknown ? "…" : percentText(c.level)}</b>
        </button>
      </li>
    {:else}
      <li class="caption">No fader, knob, group fader or effect output yet.</li>
    {/each}
  </ul>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    z-index: 40;
  }
  .chooser {
    position: fixed;
    z-index: 41;
    inset: 50% auto auto 50%;
    transform: translate(-50%, -50%);
    width: min(360px, calc(100vw - 2 * var(--pad)));
    max-height: min(640px, calc(100vh - 2 * var(--pad)));
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    box-shadow: 0 16px 50px var(--shadow);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
  }
  h3 {
    margin: 0;
    font-size: 14px;
  }
  button {
    min-height: var(--touch);
  }
  .close {
    min-width: var(--touch);
  }
  .caption {
    font-size: 12px;
    color: var(--muted);
  }
  .scopes {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .scopes button {
    flex: 1;
    font-size: 12px;
  }
  .scopes button.on {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .choice {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 8px;
    width: 100%;
    padding: 4px 10px;
    text-align: left;
  }
  .sq {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow-wrap: anywhere;
    line-height: 1.25;
  }
  small {
    font-size: 11px;
    color: var(--muted);
  }
  b {
    font-size: 12px;
  }
</style>
