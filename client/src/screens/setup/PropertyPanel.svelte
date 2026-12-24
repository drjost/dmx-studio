<script lang="ts">
  // The property panel of the selected fixtures (US-094, US-095, US-140):
  // shared values, "Differs" where they differ, only changed fields applied,
  // consecutive addresses and numbered names in address order, a warning
  // before addresses are applied, and Remove (US-138). The parent re-creates
  // the panel when the selection or its patch changes.
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { State } from "../../protocol/State";
  import { planEdit } from "../../lib/patch";
  import {
    addressWarning,
    panelChanges,
    panelMessages,
    panelSettings,
    removeMessage,
    removeQuestion,
    type PanelInput,
  } from "../../lib/setup";
  import type { Shared } from "../../lib/patch";
  import Panel from "../Panel.svelte";

  let {
    show,
    selection,
    send,
    select,
    mode: panelMode,
    close,
  }: {
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    select: (ids: number[]) => void;
    mode: "sheet" | "drawer" | "side";
    close: () => void;
  } = $props();

  // The values when the panel opened; the parent re-creates it on changes.
  // svelte-ignore state_referenced_locally
  const initial = panelSettings(show, selection);
  const value = <T,>(s: Shared<T>): T | undefined => (s.same ? s.value : undefined);
  const NONE = "\u0000none";

  let name = $state(value(initial.name) ?? "");
  let mode = $state(value(initial.mode) ?? "");
  let universe: number | null = $state(value(initial.universe) ?? null);
  let address: number | null = $state(value(initial.address) ?? null);
  let gap: number | null = $state(null);
  let group = $state(initial.group.same ? (initial.group.value ?? NONE) : "");
  const m = initial.movement;
  let invertPan: boolean | null = $state(m?.invertPan.same ? m.invertPan.value : null);
  let invertTilt: boolean | null = $state(m?.invertTilt.same ? m.invertTilt.value : null);
  let swap: boolean | null = $state(m?.swap.same ? m.swap.value : null);
  let problem = $state("");
  // A change that overlaps fixtures and waits for the operator (FR-002).
  let pending: { messages: ClientMessage[]; overlaps: string[] } | undefined = $state();

  const modes = $derived(
    show.fixture_types.find((t) => t.name === value(initial.typeName))?.modes ?? [],
  );
  const nameOf = (id: number) => show.fixtures.find((f) => f.id === id)?.name ?? String(id);

  /** What the operator entered; empty fields count as untouched. */
  // @req FR-328
  function input(): PanelInput {
    return {
      ...(name.trim() !== "" ? { name } : {}),
      ...(mode !== "" ? { mode } : {}),
      ...(universe !== null ? { universe } : {}),
      ...(address !== null ? { address } : {}),
      gap,
      ...(group !== "" ? { group: group === NONE ? null : group } : {}),
      ...(invertPan !== null ? { invertPan } : {}),
      ...(invertTilt !== null ? { invertTilt } : {}),
      ...(swap !== null ? { swap } : {}),
    };
  }

  // @req FR-329
  const warning = $derived.by(() => {
    const u = universe ?? value(initial.universe);
    if (address === null || u === undefined) return null;
    if (address === value(initial.address) && u === value(initial.universe) && !gap) return null;
    return addressWarning(show, selection, u, address, gap);
  });

  // @req FR-002, FR-222, FR-328
  function apply(event: SubmitEvent) {
    event.preventDefault();
    problem = "";
    if (universe !== null && (!Number.isInteger(universe) || universe < 1)) {
      problem = "Universes are counted from 1.";
      return;
    }
    if (address !== null && (!Number.isInteger(address) || address < 1 || address > 512)) {
      problem = "The start address is 1 to 512.";
      return;
    }
    if (gap !== null && (!Number.isInteger(gap) || gap < 0)) {
      problem = "The gap is 0 or more channels.";
      return;
    }
    const changes = panelChanges(initial, input());
    const messages = panelMessages(show, selection, changes);
    if (messages.length === 0) {
      problem = "Nothing changed.";
      return;
    }
    if (changes.edit) {
      const plan = planEdit(show, selection, changes.edit);
      if (plan.beyondLastChannel.length > 0) {
        problem = `No fixture changed: ${plan.beyondLastChannel.map(nameOf).join(", ")} would extend beyond channel 512.`;
        return;
      }
      if (plan.overlaps.length > 0) {
        pending = {
          messages: panelMessages(show, selection, changes, true),
          overlaps: plan.overlaps.map(nameOf),
        };
        return;
      }
    }
    for (const message of messages) send(message);
  }

  function confirmPending() {
    for (const message of pending?.messages ?? []) send(message);
    pending = undefined;
  }

  // @req FR-321, FR-534
  function remove() {
    const question = removeQuestion(show, selection);
    if (question !== null && !confirm(question)) return;
    send(removeMessage(selection, question !== null));
    select([]);
    close();
  }

  const differs = (s: Shared<unknown>) => (s.same ? "" : "Differs");
</script>

<!-- @req US-094, US-095, FR-219, FR-221, FR-327 -->
<Panel
  title={`${selection.length} fixture${selection.length === 1 ? "" : "s"} selected`}
  mode={panelMode}
  onclose={close}
>
  <form class="panel" onsubmit={apply}>
    <label class="wide">
      Name
      <input bind:value={name} placeholder={differs(initial.name)} />
    </label>
    {#if selection.length > 1}
      <p class="hint">Names are numbered in address order (Spot → Spot 1, Spot 2 …).</p>
    {/if}
    <label class="wide">
      Fixture type
      <input value={value(initial.typeName) ?? "Differs"} readonly />
    </label>
    <label class="wide">
      Mode
      {#if initial.modeLocked}
        <input value={value(initial.mode) ?? "Differs"} disabled />
      {:else}
        <select bind:value={mode}>
          {#if !initial.mode.same}
            <option value="" disabled>Differs</option>
          {/if}
          {#each modes as md (md.name)}
            <option value={md.name}>{md.name} ({md.channels.length} ch)</option>
          {/each}
        </select>
      {/if}
    </label>
    <label class="number">
      Universe
      <input type="number" min="1" bind:value={universe} placeholder={differs(initial.universe)} />
    </label>
    <label class="number">
      Start address
      <input
        type="number"
        min="1"
        max="512"
        bind:value={address}
        placeholder={differs(initial.address)}
      />
    </label>
    {#if selection.length > 1}
      <label class="number">
        Gap
        <input type="number" min="0" bind:value={gap} placeholder="0" />
      </label>
    {/if}
    {#if warning}
      <!-- @req FR-329 -->
      <p class={["hint", "warn", { bad: warning.others.length > 0 || warning.beyond }]}>
        Uses {warning.range}{#if warning.others.length > 0}; overlaps {warning.others.join(
            ", ",
          )}{/if}{#if warning.beyond}; runs past channel 512{/if}.
      </p>
    {/if}
    <label class="wide">
      Group
      <select bind:value={group}>
        {#if !initial.group.same}
          <option value="" disabled>Differs</option>
        {/if}
        <option value={NONE}>No group</option>
        {#each show.groups as g (g.name)}
          <option value={g.name}>{g.name}</option>
        {/each}
      </select>
    </label>
    {#if m}
      <!-- @req FR-219, FR-037, FR-327 -->
      <div class="actions orientation">
        <button
          type="button"
          class={["switch", { off: invertPan !== true }]}
          aria-pressed={invertPan === null ? "mixed" : invertPan}
          onclick={() => (invertPan = invertPan !== true)}
        >
          Invert pan{invertPan === null ? " (Differs)" : ""}
        </button>
        <button
          type="button"
          class={["switch", { off: invertTilt !== true }]}
          aria-pressed={invertTilt === null ? "mixed" : invertTilt}
          onclick={() => (invertTilt = invertTilt !== true)}
        >
          Invert tilt{invertTilt === null ? " (Differs)" : ""}
        </button>
        <button
          type="button"
          class={["switch", { off: swap !== true }]}
          aria-pressed={swap === null ? "mixed" : swap}
          onclick={() => (swap = swap !== true)}
        >
          Swap pan and tilt{swap === null ? " (Differs)" : ""}
        </button>
      </div>
    {/if}
    <p class="hint">Fields that say "Differs" stay as they are; only fields you change apply.</p>
    <div class="actions">
      <button type="button" class="danger" onclick={remove}>Remove</button>
      <!-- @req FR-214 -->
      <button type="button" onclick={() => send({ type: "Locate", fixtures: selection })}>
        Locate
      </button>
      <button type="submit" class="primary">Apply</button>
    </div>
  </form>
  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}
  {#if pending}
    <!-- @req FR-002 -->
    <div class="callout" role="alertdialog" aria-labelledby="edit-overlap-title">
      <strong id="edit-overlap-title">Addresses already in use</strong>
      <p>
        The change overlaps {pending.overlaps.join(", ")}. They would react to the same channels.
      </p>
      <div class="actions">
        <button type="button" onclick={() => (pending = undefined)}>Cancel</button>
        <button type="button" class="primary" onclick={confirmPending}>Change anyway</button>
      </div>
    </div>
  {/if}
</Panel>

<style>
  .panel {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap);
  }
  .wide {
    flex: 1 1 100%;
  }
  .number {
    flex: 1 1 5.5rem;
  }
  .hint,
  .actions {
    width: 100%;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap);
    justify-content: flex-end;
  }
  .warn {
    color: var(--info);
  }
  .warn.bad {
    color: var(--danger);
  }
  .switch {
    font-weight: 600;
    background: var(--ok-bg);
    border-color: var(--ok-line);
    color: var(--ok);
  }
  .switch.off {
    background: var(--line-strong);
    border-color: var(--muted);
    color: #fff;
  }
  .problem {
    margin-top: var(--pad);
  }
</style>
