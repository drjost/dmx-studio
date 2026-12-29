<script lang="ts">
  import Confirm from "../../components/Confirm.svelte";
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

  /** The question asked in the page. */
  let ask = $state<{
    question: string;
    action: string;
    danger?: boolean;
    value?: string;
    yes: (typed: string) => void;
  }>();

  // @req FR-321, FR-534, FR-1485
  function remove() {
    const used = removeQuestion(show, selection);
    const ids = [...selection];
    const one = show.fixtures.find((f) => f.id === ids[0]);
    ask = {
      question:
        used ??
        (ids.length === 1 && one
          ? `Delete the fixture “${one.name}”?`
          : `Delete ${ids.length} fixtures?`),
      action: "Delete",
      danger: true,
      yes: () => {
        send(removeMessage(ids, used !== null));
        select([]);
        close();
      },
    };
  }

  const differs = (s: Shared<unknown>) => (s.same ? "" : "Differs");
</script>

{#snippet form()}
  <form class="panel" onsubmit={apply}>
    <div class="dock-body fields">
      <label>
        {selection.length > 1 ? "Names (numbered in order)" : "Name"}
        <input
          bind:value={name}
          placeholder={selection.length > 1 && !initial.name.same
            ? `Differs · type a name to number them 1…${selection.length}`
            : differs(initial.name)}
        />
      </label>
      <div class="field">
        <span class="label">Fixture type</span>
        <span>{value(initial.typeName) ?? "Differs"}</span>
      </div>
      <label>
        Mode
        {#if initial.modeLocked}
          <select disabled aria-label="Mode">
            <option>{value(initial.mode) ?? "Differs"}</option>
          </select>
          <span class="plain">Only within one fixture type</span>
        {:else}
          <select bind:value={mode}>
            {#if !initial.mode.same}
              <option value="" disabled>Differs · unchanged</option>
            {/if}
            {#each modes as md (md.name)}
              <option value={md.name}>{md.name} ({md.channels.length} ch)</option>
            {/each}
          </select>
        {/if}
      </label>
      <div class="pair">
        <label>
          Universe
          <input
            class="mono"
            type="number"
            min="1"
            bind:value={universe}
            placeholder={differs(initial.universe)}
          />
        </label>
        <label class="wider">
          {selection.length > 1 ? "Start address" : "Address"}
          <input
            class="mono"
            type="number"
            min="1"
            max="512"
            bind:value={address}
            placeholder={differs(initial.address)}
          />
        </label>
      </div>
      {#if selection.length > 1}
        <span class="hint">
          Fields that say “Differs” stay as they are. A value you enter is set for all {selection.length};
          a start address gives consecutive addresses.
        </span>
        <label>
          Gap between fixtures
          <input class="mono" type="number" min="0" bind:value={gap} placeholder="0" />
        </label>
      {/if}
      <label>
        Group
        <select bind:value={group}>
          {#if !initial.group.same}
            <option value="" disabled>Differs · unchanged</option>
          {/if}
          <option value={NONE}>No group</option>
          {#each show.groups as g (g.name)}
            <option value={g.name}>{g.name}</option>
          {/each}
        </select>
      </label>
      {#if m}
        <!-- @req FR-219, FR-037, FR-327 -->
        <div class="movement">
          <span class="label">Movement</span>
          <label class="check">
            <input
              type="checkbox"
              checked={invertPan === true}
              indeterminate={invertPan === null}
              onchange={() => (invertPan = invertPan !== true)}
            />
            Invert pan{invertPan === null ? " (Differs)" : ""}
          </label>
          <label class="check">
            <input
              type="checkbox"
              checked={invertTilt === true}
              indeterminate={invertTilt === null}
              onchange={() => (invertTilt = invertTilt !== true)}
            />
            Invert tilt{invertTilt === null ? " (Differs)" : ""}
          </label>
          <label class="check">
            <input
              type="checkbox"
              checked={swap === true}
              indeterminate={swap === null}
              onchange={() => (swap = swap !== true)}
            />
            Swap pan and tilt{swap === null ? " (Differs)" : ""}
          </label>
        </div>
      {/if}
      {#if warning}
        <!-- @req FR-329 -->
        <div class={["warn", { bad: warning.others.length > 0 || warning.beyond }]} role="status">
          Uses {warning.range}{#if warning.others.length > 0}; also used by {warning.others.join(
              ", ",
            )}. You will be asked to confirm{/if}{#if warning.beyond}; runs past channel 512{/if}.
        </div>
      {/if}
      {#if problem}
        <p class="problem" role="alert">{problem}</p>
      {/if}
      {#if pending}
        <!-- @req FR-002 -->
        <div class="callout" role="alertdialog" aria-labelledby="edit-overlap-title">
          <strong id="edit-overlap-title">Addresses already in use</strong>
          <p>
            The change overlaps {pending.overlaps.join(", ")}. They would react to the same
            channels.
          </p>
          <div class="actions">
            <button type="button" onclick={() => (pending = undefined)}>Cancel</button>
            <button type="button" class="primary" onclick={confirmPending}>Change anyway</button>
          </div>
        </div>
      {/if}
    </div>
    <div class="dock-foot">
      <button type="submit" class="primary apply">Apply to {selection.length}</button>
      <button type="button" class="danger" onclick={remove}>Delete</button>
    </div>
  </form>
{/snippet}

<!-- @req US-094, US-095, FR-219, FR-221, FR-327 -->
{#if panelMode === "side"}
  <aside class="dock props" aria-label="Properties">
    <div class="dock-head">
      <h2>Properties</h2>
      <span class="sub">
        {selection.length === 1
          ? (value(initial.name) ?? "1 fixture")
          : `${selection.length} fixtures · shared settings only`}
      </span>
    </div>
    {@render form()}
  </aside>
{:else}
  <Panel
    title={`${selection.length} fixture${selection.length === 1 ? "" : "s"} selected`}
    mode={panelMode}
    onclose={close}
  >
    {@render form()}
  </Panel>
{/if}

{#if ask}
  <Confirm
    question={ask.question}
    action={ask.action}
    danger={ask.danger}
    value={ask.value}
    onyes={(typed) => {
      const asked = ask;
      ask = undefined;
      asked?.yes(typed);
    }}
    onno={() => (ask = undefined)}
  />
{/if}

<style>
  .props {
    width: 340px;
  }
  .panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    flex-wrap: nowrap;
    align-items: stretch;
  }
  .fields {
    gap: 14px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .label {
    font-size: var(--fs-label);
    font-weight: 600;
    color: var(--muted);
  }
  .plain {
    font-weight: 400;
  }
  .pair {
    display: flex;
    gap: 10px;
  }
  .pair label {
    flex: 1;
    min-width: 0;
  }
  .pair .wider {
    flex: 1.4;
  }
  .hint {
    margin-top: -6px;
  }
  .movement {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .check {
    min-height: 36px;
    gap: 10px;
  }
  .check input {
    width: 18px;
    height: 18px;
  }
  .warn {
    padding: 10px 12px;
    border-radius: var(--radius);
    background: var(--accent-bg);
    border: 1px solid var(--accent-line);
    color: var(--accent-bright);
    font-size: var(--fs-small);
    line-height: 1.45;
  }
  .warn.bad {
    background: var(--warn-bg);
    border-color: var(--warn-line);
    color: var(--warn-text);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap);
    justify-content: flex-end;
  }
  .apply {
    flex: 1;
    min-height: 44px;
  }
  .dock-foot .danger {
    min-height: 44px;
  }
</style>
