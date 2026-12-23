<script lang="ts">
  // Settings of the selected fixtures: shared values, change one for all,
  // patch a row with consecutive addresses and numbered names (US-094, US-095).
  // The parent re-creates the sheet when the selection or its patch changes.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FixtureEdit } from "./protocol/FixtureEdit";
  import type { State } from "./protocol/State";
  import { editMessage, planEdit, sharedSettings, type Shared } from "./lib/patch";

  let {
    show,
    selection,
    send,
    close,
  }: {
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    close: () => void;
  } = $props();

  const initial = () => sharedSettings(show, selection);
  const text = (s: Shared<string>) => (s.same ? s.value : "");
  const value = (s: Shared<number>) => (s.same ? s.value : null);

  const settings = $derived(sharedSettings(show, selection));
  const modes = $derived(
    show.fixture_types.find((t) => t.name === text(settings.typeName))?.modes ?? [],
  );

  let name = $state(text(initial().name));
  let mode = $state(text(initial().mode));
  let universe: number | null = $state(value(initial().universe));
  let address: number | null = $state(value(initial().address));
  let gap: number | null = $state(0);
  let problem = $state("");
  // A change that overlaps fixtures and waits for the operator (FR-002).
  let pending: { edit: FixtureEdit; overlaps: string[] } | undefined = $state();

  const nameOf = (id: number) => show.fixtures.find((f) => f.id === id)?.name ?? String(id);

  /** The settings the operator changed; untouched fields stay as they are. */
  // @req FR-220, FR-223, FR-224
  function changes(): FixtureEdit | string {
    const start = initial();
    const edit: FixtureEdit = { name: null, mode: null, universe: null, addresses: null };
    if (name.trim() !== "" && name !== text(start.name)) edit.name = name.trim();
    if (mode !== "" && mode !== text(start.mode)) edit.mode = mode;
    const u = universe;
    if (u !== null && u !== value(start.universe)) {
      if (!Number.isInteger(u) || u < 1) return "Universes are counted from 1.";
      edit.universe = u;
    }
    const a = address;
    const g = gap ?? 0;
    if (a !== null && (a !== value(start.address) || g !== 0)) {
      if (!Number.isInteger(a) || a < 1 || a > 512) return "The start address is 1 to 512.";
      if (!Number.isInteger(g) || g < 0) return "The gap is 0 or more channels.";
      edit.addresses = { start: a, gap: g };
    }
    return edit;
  }

  // @req FR-002, FR-222
  function apply(event: SubmitEvent) {
    event.preventDefault();
    problem = "";
    const edit = changes();
    if (typeof edit === "string") {
      problem = edit;
      return;
    }
    if (
      edit.name === null &&
      edit.mode === null &&
      edit.universe === null &&
      edit.addresses === null
    ) {
      problem = "Nothing changed.";
      return;
    }
    const plan = planEdit(show, selection, edit);
    if (plan.beyondLastChannel.length > 0) {
      problem = `No fixture changed: ${plan.beyondLastChannel.map(nameOf).join(", ")} would extend beyond channel 512.`;
    } else if (plan.overlaps.length > 0) {
      pending = { edit, overlaps: plan.overlaps.map(nameOf) };
    } else {
      send(editMessage(selection, edit, false));
    }
  }

  function confirmPending() {
    if (pending) send(editMessage(selection, pending.edit, true));
    pending = undefined;
  }
</script>

<!-- @req US-094, US-095, FR-219, FR-221 -->
<section class="sheet" aria-labelledby="sheet-title">
  <div class="heading">
    <h2 id="sheet-title">
      Settings of {selection.length} fixture{selection.length === 1 ? "" : "s"}
    </h2>
    <button type="button" onclick={close}>Close</button>
  </div>
  <form onsubmit={apply}>
    <label>
      Name
      <input bind:value={name} placeholder={settings.name.same ? "" : "various"} />
      {#if selection.length > 1}
        <small>A name ending with a number is counted up in the order of selection.</small>
      {/if}
    </label>
    <label>
      Fixture type
      <input value={settings.typeName.same ? settings.typeName.value : "various"} readonly />
    </label>
    <label>
      Mode
      {#if settings.modeLocked}
        <input value={settings.mode.same ? settings.mode.value : "various"} disabled />
        <small>Not changeable: {settings.modeLocked}.</small>
      {:else}
        <select bind:value={mode}>
          {#if !settings.mode.same}
            <option value="" disabled>various</option>
          {/if}
          {#each modes as m (m.name)}
            <option value={m.name}>{m.name} ({m.channels.length} ch)</option>
          {/each}
        </select>
      {/if}
    </label>
    <label>
      Universe
      <input
        type="number"
        min="1"
        bind:value={universe}
        placeholder={settings.universe.same ? "" : "various"}
      />
    </label>
    <label>
      Start address
      <input
        type="number"
        min="1"
        max="512"
        bind:value={address}
        placeholder={settings.address.same ? "" : "various"}
      />
    </label>
    {#if selection.length > 1}
      <label>
        Gap (channels)
        <input type="number" min="0" bind:value={gap} />
      </label>
    {/if}
    <button type="submit" class="primary">Apply</button>
  </form>
  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}
  {#if pending}
    <!-- @req FR-002 -->
    <div class="confirm" role="alertdialog" aria-labelledby="edit-overlap-title">
      <strong id="edit-overlap-title">Addresses already in use</strong>
      <p>
        The change overlaps {pending.overlaps.join(", ")}. They would react to the same channels.
      </p>
      <div class="confirm-actions">
        <button type="button" onclick={() => (pending = undefined)}>Cancel</button>
        <button type="button" class="primary" onclick={confirmPending}>Change anyway</button>
      </div>
    </div>
  {/if}
</section>

<style>
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }
  .heading h2 {
    margin: 0;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: end;
    margin-top: 0.5rem;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    font-size: 13px;
    color: #c9cdd3;
  }
  small {
    color: #9ba1ab;
    max-width: 16rem;
  }
  /* @req NFR-020 */
  input,
  select,
  button {
    min-height: 44px;
    font-size: 1rem;
  }
  .problem {
    background: #3a1515;
    border: 1px solid #b23a3e;
    border-radius: 12px;
    padding: 0.5rem 0.75rem;
  }
  .confirm {
    margin-top: 0.75rem;
    padding: 0.75rem;
    border: 1px solid #f5b544;
    border-radius: 12px;
    background: #211a0c;
  }
  .confirm p {
    margin: 0.4rem 0;
  }
  .confirm-actions {
    display: flex;
    gap: 0.5rem;
    justify-content: flex-end;
  }
</style>
