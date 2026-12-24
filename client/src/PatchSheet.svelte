<script lang="ts">
  // Settings of the selected fixtures: shared values, change one for all,
  // patch a row with consecutive addresses and numbered names (US-094, US-095).
  // The parent re-creates the sheet when the selection or its patch changes.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FixtureEdit } from "./protocol/FixtureEdit";
  import type { State } from "./protocol/State";
  import {
    editMessage,
    planEdit,
    sharedOrientation,
    sharedSettings,
    type Shared,
  } from "./lib/patch";

  let {
    show,
    selection,
    send,
    close,
    panel = "sheet",
  }: {
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    close: () => void;
    /** Bottom sheet, drawer over the workspace or panel beside it (FR-502). */
    panel?: "sheet" | "drawer" | "side";
  } = $props();

  const initial = () => sharedSettings(show, selection);
  const initialOrientation = () => sharedOrientation(show, selection);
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
  // Pan and tilt inverted or swapped; null where the selected heads differ (FR-219).
  const flag = (s: Shared<boolean> | undefined) => (s?.same ? s.value : null);
  const orientation = initialOrientation();
  let invertPan: boolean | null = $state(flag(orientation?.invertPan));
  let invertTilt: boolean | null = $state(flag(orientation?.invertTilt));
  let swap: boolean | null = $state(flag(orientation?.swap));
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
    // @req FR-037
    if (orientation) {
      if (invertPan !== null && invertPan !== flag(orientation.invertPan))
        edit.invert_pan = invertPan;
      if (invertTilt !== null && invertTilt !== flag(orientation.invertTilt))
        edit.invert_tilt = invertTilt;
      if (swap !== null && swap !== flag(orientation.swap)) edit.swap = swap;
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
      edit.addresses === null &&
      edit.invert_pan === undefined &&
      edit.invert_tilt === undefined &&
      edit.swap === undefined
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
<!-- @req FR-502 -->
{#if panel !== "side"}
  <div class="backdrop" role="presentation" onclick={close}></div>
{/if}
<div
  class={["sheet", panel]}
  role="dialog"
  aria-modal={panel !== "side"}
  aria-labelledby="patch-sheet-title"
>
  <div class="heading">
    <h3 id="patch-sheet-title">
      Settings of {selection.length} fixture{selection.length === 1 ? "" : "s"}
    </h3>
    <button type="button" onclick={close}>Close</button>
  </div>
  <form onsubmit={apply}>
    <label class="wide">
      Name
      <input bind:value={name} placeholder={settings.name.same ? "" : "various"} />
    </label>
    {#if selection.length > 1}
      <p class="hint">A name ending with a number is counted up in the order of selection.</p>
    {/if}
    <label class="wide">
      Fixture type
      <input value={settings.typeName.same ? settings.typeName.value : "various"} readonly />
    </label>
    <label class="wide">
      Mode
      {#if settings.modeLocked}
        <input value={settings.mode.same ? settings.mode.value : "various"} disabled />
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
    {#if settings.modeLocked}
      <p class="hint">Mode not changeable: {settings.modeLocked}.</p>
    {/if}
    <label class="number">
      Universe
      <input
        type="number"
        min="1"
        bind:value={universe}
        placeholder={settings.universe.same ? "" : "various"}
      />
    </label>
    <label class="number">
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
      <label class="number">
        Gap
        <input type="number" min="0" bind:value={gap} />
      </label>
    {/if}
    {#if orientation}
      <!-- @req FR-219, FR-037 -->
      <div class="actions orientation">
        <button
          type="button"
          class={["switch", { off: invertPan !== true }]}
          aria-pressed={invertPan === null ? "mixed" : invertPan}
          onclick={() => (invertPan = invertPan !== true)}
        >
          Invert pan{invertPan === null ? " (various)" : ""}
        </button>
        <button
          type="button"
          class={["switch", { off: invertTilt !== true }]}
          aria-pressed={invertTilt === null ? "mixed" : invertTilt}
          onclick={() => (invertTilt = invertTilt !== true)}
        >
          Invert tilt{invertTilt === null ? " (various)" : ""}
        </button>
        <button
          type="button"
          class={["switch", { off: swap !== true }]}
          aria-pressed={swap === null ? "mixed" : swap}
          onclick={() => (swap = swap !== true)}
        >
          Swap pan and tilt{swap === null ? " (various)" : ""}
        </button>
      </div>
    {/if}
    <div class="actions">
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
</div>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
  }
  h3 {
    margin: 0;
    font-size: var(--fs);
    color: var(--text);
    text-transform: none;
    letter-spacing: normal;
  }
  form {
    margin-top: var(--gap);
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
  .problem {
    margin-top: var(--pad);
  }
</style>
