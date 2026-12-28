<script lang="ts">
  import Confirm from "../components/Confirm.svelte";
  // The panels of a row: Apply to, "(lane) drives", where an input comes
  // from, the order, and the menu of the instance.
  import {
    channelItems,
    connectMessages,
    connectable,
    controlsPage,
    definitionOf,
    duplicateInstance,
    inputRows,
    makeControls,
    orderRows,
    errorsOf,
    sourceChoices,
    targetItems,
    type LiveLevels,
    type Matrix,
  } from "../lib/effectscreen";
  import { range, withFade } from "../lib/effects";
  import { instanceLanes } from "../lib/mixing";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { EffectInstance } from "../protocol/EffectInstance";
  import type { ScreenContext } from "../screens/context";
  import type { Popup } from "./popup";
  import { createHold } from "../lib/hold.svelte";

  let {
    ctx,
    instance,
    popup,
    setPopup,
    live,
    grid,
  }: {
    ctx: ScreenContext;
    instance: EffectInstance;
    popup: Popup;
    setPopup: (popup: Popup | undefined) => void;
    live: LiveLevels;
    grid: Matrix;
  } = $props();

  const show = $derived(ctx.show);
  const send = (messages: ClientMessage[]) => messages.forEach((m) => ctx.send(m));

  // ---- "(lane) drives"
  const column = $derived(
    popup.kind === "cell" && popup.column !== undefined
      ? grid.columns.find((c) => c.key === popup.column)
      : undefined,
  );
  const scopes = $derived(column?.scopes ?? [{ label: "All", target: undefined }]);
  const scope = $derived(
    scopes.find((s) => popup.kind === "cell" && s.label === popup.scope) ?? scopes[0],
  );
  const cellItems = $derived(
    popup.kind === "cell" ? channelItems(show, instance, popup.lane, scope?.target) : [],
  );
  // ---- an input
  const input = $derived(
    popup.kind === "input"
      ? connectable(definitionOf(show, instance)).find((i) => i.name === popup.input)
      : undefined,
  );
  const sources = $derived(input ? sourceChoices(show, instance, input.name) : []);
  // @req FR-1506
  const hold = createHold();
  const fixedKey = $derived(`${instance.name}/${input?.name}`);
  const fixed = $derived(hold.show(fixedKey, reportedFixed()));
  function reportedFixed(): number {
    if (!input) return 0;
    const connection = instance.inputs?.[input.name];
    if (connection?.from === "Fixed") return connection.value;
    const row = inputRows(show, instance, live).find((r) => r.name === input.name);
    const [low, high] = range(input.kind);
    const value = low + (row?.share ?? 0) * (high - low);
    const whole = input.kind.type === "Dmx8" || input.kind.type === "Dmx16";
    return whole ? Math.round(value) : Math.round(value * 100) / 100;
  }
  const bounds = $derived(input ? range(input.kind) : ([0, 1] as [number, number]));
  const setFixed = (value: number) => {
    if (!input) return;
    hold.move(fixedKey, value, reportedFixed);
    send(connectMessages(show, instance, input.name, { from: "Fixed", value }));
  };

  // ---- the order
  const entries = $derived(popup.kind === "order" ? orderRows(show, instance) : []);
  const several = $derived(
    (instance.targets ?? []).filter((t) => t.type !== "GroupChannel").length > 1,
  );

  // ---- the menu (FR-988)
  const page = $derived(controlsPage(show, instance.name));
  let made = $state(false);
  function rename(to: string) {
    const name = to.trim();
    if (!name || name === instance.name) return;
    ctx.send({ type: "RenameEffectInstance", from: instance.name, to: name });
    setPopup(undefined);
  }
  function controls() {
    if (page) {
      ctx.open("Live");
      return;
    }
    send(makeControls(show, instance.name, live));
    made = true;
  }
  function duplicate() {
    const message = duplicateInstance(show, instance.name);
    if (message) ctx.send(message);
    setPopup(undefined);
  }
  let deleting = $state(false);
  // @req FR-1485
  function remove() {
    ctx.send({ type: "RemoveEffectInstance", name: instance.name });
    setPopup(undefined);
  }

  const title = $derived(
    popup.kind === "targets"
      ? "Apply to"
      : popup.kind === "cell"
        ? `${popup.lane} drives`
        : popup.kind === "input"
          ? `${popup.input} comes from`
          : popup.kind === "order"
            ? `Order of ${instance.name}`
            : "Effect",
  );
  const hint = $derived.by(() => {
    if (popup.kind === "targets")
      return "Tick a whole group or any fixtures. Channels connect by name.";
    if (popup.kind === "cell") {
      if (!(instance.targets ?? []).length) return "Choose a group or fixtures first.";
      const channel = scope?.target?.type === "GroupChannel" ? scope.target : undefined;
      return errorsOf(show, instance).some(
        (e) =>
          e.output === popup.lane && e.group === channel?.group && e.channel === channel.channel,
      )
        ? `${popup.lane} has a different value for each fixture, but a group channel takes only one. It drives nothing there. Choose Nothing, or apply the group itself.`
        : "";
    }
    if (popup.kind === "order") {
      return "A group keeps its own order. Single fixtures can go anywhere, also in between. For another order inside a group, apply its fixtures one by one.";
    }
    return "";
  });

  function shown(node: HTMLElement) {
    node.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }
</script>

<div class={["pop", popup.kind]} role="dialog" aria-label={title} tabindex="-1" {@attach shown}>
  <div class="top">
    <span class="heading">{title}</span>
    <button type="button" class="done" onclick={() => setPopup(undefined)}>Done</button>
  </div>
  {#if hint}<p class="hint">{hint}</p>{/if}

  {#if popup.kind === "targets"}
    <!-- @req FR-960: a fixture stands under each of its groups, so the key has the place. -->
    {#each targetItems(show, instance) as t, place (`${place}:${t.key}`)}
      <button
        type="button"
        class={["item", { on: t.mark === "✓", child: t.depth === 1 }]}
        aria-pressed={t.mark === "✓"}
        onclick={() => send(t.messages)}
      >
        <span class="mark">{t.mark}</span>
        <span class="grow">{t.label}</span>
        <span class="note">{t.note}</span>
      </button>
    {/each}
  {:else if popup.kind === "cell"}
    {#if (instance.targets ?? []).length}
      <div class="scopes">
        <span class="note">Set for</span>
        {#each scopes as s (s.label)}
          <button
            type="button"
            class={["chip", { on: s.label === scope?.label }]}
            aria-pressed={s.label === scope?.label}
            onclick={() => setPopup({ ...popup, scope: s.label })}
          >
            {s.label}
          </button>
        {/each}
      </div>
      {#each cellItems as item (item.label)}
        <button
          type="button"
          class={["item", { on: item.on }]}
          aria-pressed={item.on}
          onclick={() => send(item.messages)}
        >
          <span class="mark">{item.on ? "✓" : ""}</span>
          <span class="grow">{item.label}</span>
          <span class="note">{item.note}</span>
        </button>
      {/each}
    {/if}
    {#if !instanceLanes(show, instance).length}
      <p class="hint">The effect publishes no output yet.</p>
    {/if}
  {:else if popup.kind === "input" && input}
    <div class="fixed">
      <span>Fixed</span>
      {#if input.kind.type === "Switch"}
        <input
          type="checkbox"
          aria-label={`Value of input ${input.name}`}
          checked={fixed >= 0.5}
          onchange={(e) => setFixed(e.currentTarget.checked ? 1 : 0)}
        />
      {:else}
        <input
          type="range"
          aria-label={`${input.name} slider`}
          min={bounds[0]}
          max={bounds[1]}
          step={input.kind.type === "Dmx8" || input.kind.type === "Dmx16" ? 1 : "any"}
          value={fixed}
          oninput={(e) => setFixed(Number(e.currentTarget.value))}
        />
        <input
          type="number"
          class="value"
          aria-label={`Value of input ${input.name}`}
          step="any"
          value={fixed}
          onchange={(e) => setFixed(Number(e.currentTarget.value))}
        />
      {/if}
    </div>
    {#each sources as s (`${s.note}:${s.label}`)}
      <button
        type="button"
        class={["item", { on: s.on }]}
        aria-pressed={s.on}
        onclick={() => send(s.messages)}
      >
        <span class="mark">{s.on ? "✓" : ""}</span>
        <span class="grow">{s.label}</span>
        <span class="note">{s.note}</span>
      </button>
    {/each}
  {:else if popup.kind === "order"}
    {#each entries as e (e.key)}
      <div
        class={[
          "entry",
          { group: e.group, indent: e.indent, on: popup.fixture === e.fixture && !e.group },
        ]}
      >
        <span class="no">{e.no}</span>
        <span class="grow">{e.label}</span>
        {#if e.up || e.down}
          <button
            type="button"
            class="move"
            disabled={!e.up}
            aria-label={`Move ${e.label} earlier`}
            onclick={() => e.up && ctx.send(e.up)}
          >
            ↑
          </button>
          <button
            type="button"
            class="move"
            disabled={!e.down}
            aria-label={`Move ${e.label} later`}
            onclick={() => e.down && ctx.send(e.down)}
          >
            ↓
          </button>
        {/if}
      </div>
    {/each}
    <!-- @req FR-965 -->
    <button
      type="button"
      class="item"
      onclick={() => ctx.send({ type: "SortEffectByStage", name: instance.name })}
    >
      <span class="mark"></span>
      <span class="grow">Sort by stage position</span>
      <span class="note">left to right, once</span>
    </button>
    {#if several}
      {#each [false, true] as each (each)}
        <button
          type="button"
          class={["item", { on: (instance.each_target ?? false) === each }]}
          aria-pressed={(instance.each_target ?? false) === each}
          onclick={() => ctx.send({ type: "SetEffectEachTarget", name: instance.name, on: each })}
        >
          <span class="mark">{(instance.each_target ?? false) === each ? "✓" : ""}</span>
          <span class="grow">{each ? "Each target on its own" : "One run through all"}</span>
        </button>
      {/each}
    {/if}
  {:else if popup.kind === "menu"}
    <label class="field">
      Name
      <input value={instance.name} onchange={(e) => rename(e.currentTarget.value)} />
    </label>
    <!-- @req FR-818 -->
    <label class="field">
      Fade (s)
      <input
        type="number"
        min="0"
        step="0.1"
        value={(instance.fade_ms ?? 0) / 1000}
        onchange={(e) =>
          ctx.send({
            type: "SetEffectInstance",
            instance: withFade(instance, String(Number(e.currentTarget.value) * 1000)),
          })}
      />
    </label>
    <!-- @req FR-989 -->
    <button type="button" class="item" onclick={controls}>
      <span class="mark"></span>
      <span class="grow">{page ? "Show controls" : "Add controls to Live"}</span>
      <span class="note">{page ? `page ${page}` : "Live page"}</span>
    </button>
    {#if made}
      <p class="hint" role="status">
        Added a page to Live. Every input is now connected to its own control.
      </p>
    {/if}
    <button type="button" class="item" onclick={duplicate}>
      <span class="mark"></span><span class="grow">Duplicate</span>
    </button>
    <button type="button" class="item remove" onclick={() => (deleting = true)}>
      <span class="mark"></span><span class="grow">Delete</span>
    </button>
  {/if}
</div>

{#if deleting}
  <Confirm
    question={`Delete the effect “${instance.name}”?`}
    action="Delete"
    danger
    onyes={remove}
    onno={() => (deleting = false)}
  />
{/if}

<style>
  .pop {
    position: absolute;
    top: calc(100% - 4px);
    z-index: 20;
    box-sizing: border-box;
    width: 320px;
    max-width: calc(100% - 16px);
    max-height: 440px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px;
    border: 1px solid var(--accent);
    border-radius: 10px;
    background: var(--surface-3);
    box-shadow: 0 10px 28px var(--shadow);
  }
  .input {
    left: 16px;
  }
  .menu {
    left: calc(var(--ins) + 30px);
  }
  .targets,
  .cell,
  .order {
    right: 16px;
  }
  button {
    min-height: 0;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .heading {
    flex: 1;
    min-width: 0;
    font-size: 13px;
    font-weight: 700;
  }
  .done {
    min-height: 28px;
    padding: 0 11px;
  }
  .hint {
    margin: 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--label);
  }
  .item {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 8px;
    width: 100%;
    min-height: 32px;
    padding: 3px 8px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    font-size: 13px;
    font-weight: 500;
    text-align: left;
  }
  .item:hover {
    background: var(--line);
  }
  .item.on {
    background: var(--accent-bg);
    border-color: var(--accent-line);
  }
  .item.child {
    padding-left: 26px;
  }
  .item.remove {
    color: var(--danger);
  }
  .mark {
    width: 12px;
    font-weight: 700;
    color: var(--accent-text);
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .note {
    font-size: 12px;
    font-weight: 400;
    color: var(--muted);
  }
  .scopes {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    padding-bottom: 4px;
  }
  .chip {
    min-height: 28px;
    padding: 0 8px;
    border-radius: 6px;
    background: var(--bg);
    font-size: 12px;
  }
  .chip.on {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .fixed {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 8px;
    min-height: 34px;
    font-size: 13px;
  }
  .fixed input[type="range"] {
    flex: 1;
    min-width: 0;
  }
  .value {
    width: 72px;
    height: 30px;
    padding: 0 6px;
  }
  .entry {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding-left: 4px;
    border-radius: 6px;
    font-size: 13px;
  }
  .entry.group {
    font-weight: 700;
  }
  .entry.indent {
    padding-left: 20px;
  }
  .entry.on {
    background: var(--accent-bg);
  }
  .no {
    width: 20px;
    font-size: 12px;
    font-weight: 700;
    color: var(--accent-text);
  }
  .move {
    min-height: 28px;
    padding: 0 9px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--label);
  }
  .field input {
    height: 34px;
    padding: 0 8px;
    font-size: 13px;
    color: var(--text);
  }
</style>
