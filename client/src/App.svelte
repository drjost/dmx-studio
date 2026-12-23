<script lang="ts">
  // The shell (ADR-0040): top bar with connection, Freeze and Blackout,
  // notices, four areas as tabs at the bottom or in a rail on the left.
  import type { State } from "./protocol/State";
  import type { Attribute } from "./protocol/Attribute";
  import { Connection, serverUrl, type Status } from "./lib/connection";
  import Settings from "./Settings.svelte";
  import ChannelView from "./ChannelView.svelte";
  import Scenes from "./Scenes.svelte";
  import ControlPages from "./ControlPages.svelte";
  import Projects from "./Projects.svelte";
  import PatchSheet from "./PatchSheet.svelte";
  import type { ProjectList } from "./lib/connection";
  import { planAdd, type AddPlan } from "./lib/addresses";
  import { attributesOf, levelOf, setMessage, toggle } from "./lib/show";
  import {
    AREAS,
    blackoutMessage,
    freezeMessage,
    notices,
    tabPlacement,
    type Area,
  } from "./lib/shell";

  let show: State | undefined = $state();
  let error = $state("");
  let selection: number[] = $state([]);
  // Fixtures selected in the Patch area, in the order of selection (US-094).
  let patchSelection: number[] = $state([]);
  let status = $state<Status>("connecting");
  let projects: ProjectList | undefined = $state();
  let area: Area = $state("Play");
  let width = $state(360);
  let height = $state(640);

  const connection = new Connection(serverUrl(window.location), {
    state: (s) => (show = s),
    error: (e) => (error = e),
    status: (s) => (status = s),
    projects: (p) => (projects = p),
  });

  let name = $state("");
  let typeName = $state("");
  let universe = $state(1);
  let address = $state(1);

  const fixtureType = $derived(show?.fixture_types.find((t) => t.name === typeName));
  const attributes = $derived(show ? attributesOf(show, selection) : []);
  // Re-creates the settings sheet when the selection or its patch changes.
  const patchSelected = $derived(
    patchSelection.filter((id) => show?.fixtures.some((f) => f.id === id)),
  );
  const sheetKey = $derived(
    JSON.stringify(
      patchSelected.map((id) => {
        const f = show?.fixtures.find((x) => x.id === id);
        return f ? [f.id, f.name, f.mode, f.universe, f.address] : [id];
      }),
    ),
  );
  // @req NFR-012
  const placement = $derived(tabPlacement(width, height));

  const statusText = $derived(
    status === "connected"
      ? "Connected"
      : status === "outdated"
        ? "Connection lost, reconnecting …"
        : "Connecting …",
  );

  // An add that overlaps other fixtures and waits for the operator (FR-002).
  let pending: { plan: AddPlan; count: number } | undefined = $state();

  // @req FR-002, FR-003
  function add(event: SubmitEvent) {
    event.preventDefault();
    const mode = fixtureType?.modes[0];
    if (!show || !fixtureType || !mode) return;
    error = "";
    const count = mode.channels.length;
    const plan = planAdd(
      show,
      { name: name || fixtureType.name, typeName: fixtureType.name, mode: mode.name, count },
      universe,
      address,
    );
    if (plan.error) {
      error = plan.error;
    } else if (plan.overlaps.length > 0) {
      pending = { plan, count };
    } else {
      sendAdd(plan, count);
    }
  }

  function sendAdd(plan: AddPlan, count: number) {
    if (plan.message) connection.send(plan.message);
    address += count;
    name = "";
    pending = undefined;
  }

  function set(attribute: Attribute, event: Event) {
    const level = Number((event.target as HTMLInputElement).value);
    connection.send(setMessage(selection, attribute, level));
  }

  const send = (m: Parameters<typeof connection.send>[0]) => connection.send(m);
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} />

<div class={["shell", placement]}>
  <!-- @req FR-026, FR-028, FR-011 -->
  <header class="top">
    <div class="name">
      <span class="title">dmx-studio</span>
      <span class={["status", status]} role="status">
        <span class="dot" aria-hidden="true"></span>{statusText}
      </span>
    </div>
    {#if show}
      <div class="safety">
        <button
          type="button"
          class={["freeze", { on: show.frozen }]}
          aria-pressed={show.frozen}
          onclick={() => send(freezeMessage(show!))}
        >
          Freeze
        </button>
        <button
          type="button"
          class={["blackout", { on: show.blackout }]}
          aria-pressed={show.blackout}
          onclick={() => send(blackoutMessage(show!))}
        >
          Blackout
        </button>
      </div>
    {/if}
  </header>

  {#if show}
    {#each notices(show) as notice (notice.kind)}
      <p class={["notice", notice.kind]} role="status">{notice.text}</p>
    {/each}
  {/if}

  {#if status === "outdated"}
    <p class="notice outdated" role="status">
      Connection to the server lost. The values shown may be outdated; reconnecting …
    </p>
  {/if}

  <div class="body">
    <main>
      {#if error}
        <p class="error" role="alert">
          {error}
          <button type="button" class="dismiss" onclick={() => (error = "")}>OK</button>
        </p>
      {/if}

      {#if !show}
        <p class="empty">Connecting to the server …</p>
      {:else if area === "Play"}
        <ControlPages {show} {selection} {send} {width} {height} />
      {:else if area === "Programme"}
        <section>
          <h2>Select fixtures</h2>
          {#if show.fixtures.length === 0}
            <p class="empty">No fixtures yet. Add them under Patch.</p>
          {:else}
            <ul class="fixtures">
              {#each show.fixtures as f (f.id)}
                <li>
                  <label class={{ selected: selection.includes(f.id) }}>
                    <input
                      type="checkbox"
                      checked={selection.includes(f.id)}
                      onchange={() => (selection = toggle(selection, f.id))}
                    />
                    <strong>{f.name}</strong>
                    <small>{f.type_name} · U{f.universe}.{f.address}</small>
                  </label>
                </li>
              {/each}
            </ul>
          {/if}
        </section>

        {#if attributes.length > 0}
          <section>
            <h2>Selected fixtures</h2>
            {#each attributes as attribute (attribute)}
              <label class="fader">
                <span>{attribute}</span>
                <input
                  type="range"
                  min="0"
                  max="100"
                  step="1"
                  value={levelOf(show, selection, attribute)}
                  oninput={(e) => set(attribute, e)}
                />
                <output>{Math.round(levelOf(show, selection, attribute))} %</output>
              </label>
            {/each}
          </section>
        {/if}
        <Scenes {show} {selection} {send} />
      {:else if area === "Patch"}
        <section>
          <h2>Add fixture</h2>
          <form onsubmit={add}>
            <label>
              Type
              <select bind:value={typeName} required>
                <option value="" disabled>choose …</option>
                {#each show.fixture_types as t (t.name)}
                  <option value={t.name}>{t.name}</option>
                {/each}
              </select>
            </label>
            <label>Name <input bind:value={name} placeholder={typeName || "name"} /></label>
            <label>Universe <input type="number" min="1" bind:value={universe} required /></label>
            <label>
              Address <input type="number" min="1" max="512" bind:value={address} required />
            </label>
            <button type="submit" class="primary" disabled={!fixtureType}>Add</button>
          </form>
          {#if pending}
            <!-- @req FR-002 -->
            <div class="confirm" role="alertdialog" aria-labelledby="overlap-title">
              <strong id="overlap-title">Addresses already in use</strong>
              <p>
                Universe {universe}, address {address} overlaps {pending.plan.overlaps.join(", ")}.
                Both would react to the same channels.
              </p>
              <div class="confirm-actions">
                <button type="button" onclick={() => (pending = undefined)}>Cancel</button>
                <button
                  type="button"
                  class="primary"
                  onclick={() => sendAdd(pending!.plan, pending!.count)}
                >
                  Add anyway
                </button>
              </div>
            </div>
          {/if}
        </section>
        <section>
          <h2>Fixtures</h2>
          {#if show.fixtures.length === 0}
            <p class="empty">No fixtures yet.</p>
          {:else}
            <!-- @req US-094, FR-219 -->
            <ul class="fixtures">
              {#each show.fixtures as f (f.id)}
                <li>
                  <label class={{ selected: patchSelection.includes(f.id) }}>
                    <input
                      type="checkbox"
                      checked={patchSelection.includes(f.id)}
                      onchange={() => (patchSelection = toggle(patchSelection, f.id))}
                    />
                    <strong>{f.name}</strong>
                    <small>{f.type_name} · {f.mode} · U{f.universe}.{f.address}</small>
                  </label>
                </li>
              {/each}
            </ul>
          {/if}
        </section>
        {#if patchSelected.length > 0}
          {#key sheetKey}
            <PatchSheet
              {show}
              selection={patchSelected}
              {send}
              close={() => (patchSelection = [])}
            />
          {/key}
        {/if}
      {:else}
        <section>
          <div class="heading">
            <h2>Output</h2>
            <!-- @req FR-136 -->
            <button
              type="button"
              class={["switch", { off: !show.output_enabled }]}
              aria-pressed={show.output_enabled}
              onclick={() => send({ type: "SetOutputEnabled", enabled: !show!.output_enabled })}
            >
              DMX output {show.output_enabled ? "on" : "off"}
            </button>
          </div>
        </section>
        <Settings {show} {send} />
        <Projects {show} {projects} {send} />
        <ChannelView {show} {send} />
      {/if}
    </main>

    <!-- @req NFR-012 -->
    <nav aria-label="Main">
      {#each AREAS as a (a)}
        <button
          type="button"
          aria-current={area === a ? "page" : undefined}
          onclick={() => (area = a)}
        >
          <span class="icon" aria-hidden="true">
            {#if a === "Play"}▮▮▮{:else if a === "Programme"}◆{:else if a === "Patch"}⊞{:else}⚙{/if}
          </span>
          {a}
        </button>
      {/each}
    </nav>
  </div>
</div>

<style>
  :global(body) {
    margin: 0;
    font-family: Inter, system-ui, sans-serif;
    font-size: 15px;
    background: #0e0f12;
    color: #e8eaed;
  }
  :global(a) {
    color: #f5b544;
  }
  :global(button),
  :global(input),
  :global(select) {
    font: inherit;
    color: inherit;
  }
  :global(input),
  :global(select) {
    background: #16181d;
    border: 1px solid #3a3f48;
    border-radius: 10px;
    padding: 0 0.75rem;
  }
  :global(button) {
    background: #23262d;
    border: 1px solid #3a3f48;
    border-radius: 10px;
    padding: 0 0.9rem;
    cursor: pointer;
  }
  :global(button:disabled) {
    opacity: 0.5;
    cursor: default;
  }
  :global(button.primary),
  :global(form button[type="submit"]) {
    background: #f5b544;
    border-color: #f5b544;
    color: #1a1200;
    font-weight: 600;
  }
  :global(:focus-visible) {
    outline: 2px solid #f5b544;
    outline-offset: 2px;
  }
  :global(h2) {
    font-size: 13px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: #9ba1ab;
    margin: 0 0 0.5rem;
  }
  :global(main section) {
    padding: 0;
    margin-bottom: 1.25rem;
  }

  .shell {
    height: 100vh;
    height: 100dvh;
    display: flex;
    flex-direction: column;
  }
  .top {
    height: 60px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 12px 0 16px;
    background: #15171b;
    border-bottom: 1px solid #23262d;
  }
  .name {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    font-weight: 700;
    font-size: 16px;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: #f5b544;
  }
  .status.connected {
    color: #7ee2a8;
  }
  .status.outdated {
    color: #ff9a9a;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: currentColor;
  }
  .safety {
    display: flex;
    gap: 8px;
  }
  /* @req NFR-020 */
  .safety button {
    min-height: 44px;
    font-size: 14px;
    font-weight: 600;
  }
  .freeze {
    border-color: #3b6fb0;
    color: #9cc8ff;
  }
  .freeze.on {
    background: #5ea8ff;
    color: #04101f;
  }
  .blackout {
    border-color: #b23a3e;
    color: #ff9a9a;
  }
  .blackout.on {
    background: #ff6b6b;
    color: #1a0505;
  }
  .notice {
    flex-shrink: 0;
    margin: 0;
    padding: 8px 16px;
    font-size: 13px;
    font-weight: 600;
  }
  .notice.blackout {
    background: #ff6b6b;
    color: #1a0505;
  }
  .notice.output {
    background: #3a3f48;
    color: #fff;
  }
  .notice.freeze {
    background: #5ea8ff;
    color: #04101f;
  }
  .notice.outdated {
    background: #f5b544;
    color: #1a1200;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .rail .body {
    flex-direction: row-reverse;
  }
  main {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: 16px;
  }
  nav {
    flex-shrink: 0;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    background: #15171b;
    border-top: 1px solid #23262d;
  }
  .rail nav {
    width: 88px;
    grid-template-columns: 1fr;
    grid-auto-rows: 72px;
    border-top: 0;
    border-right: 1px solid #23262d;
  }
  /* @req NFR-020 */
  nav button {
    min-height: 60px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    background: transparent;
    border: 0;
    border-radius: 0;
    color: #9ba1ab;
    font-size: 12px;
    font-weight: 600;
  }
  nav button[aria-current="page"] {
    color: #f5b544;
  }
  .icon {
    font-size: 18px;
    line-height: 1;
  }

  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }
  .heading h2 {
    margin: 0;
  }
  /* @req NFR-020 */
  .switch {
    min-height: 44px;
    background: #1f3a2a;
    border-color: #4ade80;
    color: #7ee2a8;
    font-weight: 600;
  }
  .switch.off {
    background: #3a3f48;
    border-color: #9ba1ab;
    color: #fff;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: end;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    font-size: 13px;
    color: #c9cdd3;
  }
  /* @req NFR-020 */
  input,
  select,
  button {
    min-height: 44px;
    font-size: 1rem;
  }
  .fixtures {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    gap: 0.5rem;
  }
  .fixtures {
    grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
  }
  .fixtures label {
    flex-direction: row;
    align-items: center;
    padding: 0.5rem 0.75rem;
    background: #16181d;
    border: 1px solid #23262d;
    border-radius: 12px;
    min-height: 44px;
    color: #e8eaed;
  }
  .fixtures label.selected {
    border-color: #f5b544;
    background: #211a0c;
  }
  small {
    color: #9ba1ab;
  }
  .fader {
    flex-direction: row;
    align-items: center;
    gap: 1rem;
    color: #e8eaed;
  }
  .fader span {
    width: 6rem;
  }
  .fader input {
    flex: 1;
    accent-color: #f5b544;
  }
  .empty {
    color: #9ba1ab;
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
  .error {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    background: #3a1515;
    border: 1px solid #b23a3e;
    border-radius: 12px;
    padding: 0.5rem 0.75rem;
    margin: 0 0 1rem;
  }
</style>
