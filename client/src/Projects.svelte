<script lang="ts">
  import Confirm from "./components/Confirm.svelte";
  import { onMount } from "svelte";
  import type { State } from "./protocol/State";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { OnClash } from "./protocol/OnClash";
  import type { Outputs } from "./protocol/Outputs";
  import type { ProjectRow } from "./protocol/ProjectRow";
  import type { ProjectList } from "./lib/connection";
  import PhoneSheet from "./phone/PhoneSheet.svelte";
  import { messages } from "./lib/messages.svelte";
  import {
    addDemoMessage,
    addToLibraryMessage,
    createProjectMessage,
    deleteProjectMessage,
    exportUrl,
    importProjectMessage,
    needsClashQuestion,
    newerText,
    renameProjectMessage,
    switchFadeMessage,
    switchProjectMessage,
    switchQuestion,
    uploadProject,
  } from "./lib/projects";

  let {
    show,
    projects,
    send,
    phone = false,
  }: {
    show: State;
    projects: ProjectList | undefined;
    send: (message: ClientMessage) => void;
    /** Draws the list for the phone, the actions of a row in a sheet (FR-1205, FR-1206). */
    phone?: boolean;
  } = $props();

  const rows: ProjectRow[] = $derived(projects?.projects ?? []);
  const active: string | null = $derived(projects?.active ?? show.project ?? null);

  let problem = $state("");
  let newName = $state("");
  let fadeSeconds = $state(3);
  let importing: ProjectRow | undefined = $state();
  /** The project whose sheet is open on the phone (FR-1206). */
  let chosen: string | undefined = $state();
  const chosenRow = $derived(rows.find((r) => r.name === chosen));
  function closeSheet() {
    chosen = undefined;
    importing = undefined;
  }
  let outputs: Outputs = $state("FromFile");
  let onClash: OnClash = $state("Copy");

  // The fixture types the active project uses, which can go to the library.
  const usedTypes = $derived(
    [...new Set(show.fixtures.map((f) => f.type_name))].sort((a, b) => a.localeCompare(b)),
  );

  $effect(() => {
    if (projects) fadeSeconds = projects.switch_fade_ms / 1000;
  });

  // @req FR-152
  function refresh() {
    send({ type: "ListProjects" });
  }

  onMount(refresh);

  /** The question asked in the page. */
  let ask = $state<{
    question: string;
    action: string;
    danger?: boolean;
    value?: string;
    yes: (typed: string) => void;
  }>();

  // @req FR-159, FR-160
  function switchTo(name: string) {
    if (name === active) return;
    ask = {
      question: switchQuestion(name),
      action: "Switch",
      yes: () => {
        const message = switchProjectMessage(name, active, () => true);
        if (message) send(message);
        closeSheet();
      },
    };
  }

  // @req FR-151
  async function upload(event: Event) {
    const input = event.target as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    problem = (await uploadProject(file, (url, init) => fetch(url, init))) ?? "";
    input.value = "";
  }

  function startImport(row: ProjectRow) {
    importing = row;
    outputs = "FromFile";
    onClash = "Copy";
  }

  // @req FR-153, FR-154, FR-155, FR-159
  function confirmImport(event: SubmitEvent) {
    event.preventDefault();
    const row = importing;
    if (!row?.file) return;
    const clash = needsClashQuestion(row.file, rows) ? onClash : null;
    const replacesActive = clash === "Replace" && row.name === active;
    const file = row.file;
    const run = () => {
      send(importProjectMessage(file, outputs, clash));
      if (clash === null) messages.confirm(`Project “${row.name}” added.`);
      else if (clash === "Copy") messages.confirm(`Project “${row.name}” added as a copy.`);
      closeSheet();
    };
    if (!replacesActive) return run();
    ask = {
      question: `Replace the active project “${row.name}”? The output fades to the file.`,
      action: "Replace",
      danger: true,
      yes: run,
    };
  }

  // @req FR-161
  function create(event: SubmitEvent) {
    event.preventDefault();
    if (!newName.trim()) return;
    send(createProjectMessage(newName));
    // @req FR-1615
    messages.confirm(`Project “${newName.trim()}” added.`);
    newName = "";
  }

  /** The stored projects when "Add demo venue" was pressed, until the list changes. */
  let beforeDemo: string[] | undefined;
  const stored = () => rows.filter((r) => r.stored).map((r) => r.name);

  // @req FR-1631, US-909
  function addDemo() {
    // Without a list nothing tells which project is new.
    beforeDemo = projects ? stored() : undefined;
    send(addDemoMessage());
  }

  // The server names the copy: the next list that differs tells it.
  // @req FR-1615, FR-1631
  $effect(() => {
    const names = stored();
    const before = beforeDemo;
    if (!before) return;
    const added = names.filter((n) => !before.includes(n));
    if (added.length === 0 && before.every((n) => names.includes(n))) return;
    beforeDemo = undefined;
    const demo = added.find((n) => n.startsWith("Demo Venue"));
    if (demo) messages.confirm(`Project “${demo}” added.`);
  });

  // @req FR-161
  function rename(name: string) {
    ask = {
      question: `New name for the project “${name}”`,
      action: "Rename",
      value: name,
      yes: (to) => {
        if (!to.trim() || to.trim() === name) return;
        send(renameProjectMessage(name, to));
        closeSheet();
      },
    };
  }

  // @req FR-161, FR-162
  function remove(name: string) {
    ask = {
      question: `Delete the project “${name}”? This cannot be undone.`,
      action: "Delete",
      danger: true,
      yes: () => {
        send(deleteProjectMessage(name));
        closeSheet();
      },
    };
  }

  // @req FR-165
  function setFade(event: SubmitEvent) {
    event.preventDefault();
    send(switchFadeMessage(fadeSeconds));
  }
</script>

{#snippet words(row: ProjectRow)}
  <strong>{row.name}</strong>
  <small>
    {row.stored ? "on the server" : "file only"}{row.file ? ` · file ${row.file}` : ""}
  </small>
  {#if newerText(row)}<small>{newerText(row)}</small>{/if}
{/snippet}

{#snippet actions(row: ProjectRow)}
  {#if row.stored && row.name !== active}
    <button type="button" onclick={() => switchTo(row.name)}>Switch</button>
  {/if}
  {#if row.file}
    <button type="button" onclick={() => startImport(row)}>Import file</button>
  {/if}
  {#if row.stored}
    <a class="button" href={exportUrl(row.name)} download>Export</a>
    <button type="button" onclick={() => rename(row.name)}>Rename</button>
    {#if row.name !== active}
      <button type="button" class="danger" onclick={() => remove(row.name)}>Delete</button>
    {/if}
  {/if}
{/snippet}

{#snippet importForm(from: ProjectRow)}
  <form class="callout" onsubmit={confirmImport}>
    <h3>Import {from.file}</h3>
    <fieldset>
      <legend>Outputs</legend>
      <label>
        <input type="radio" bind:group={outputs} value="FromFile" /> those of the file
      </label>
      <label>
        <input type="radio" bind:group={outputs} value="FromActive" /> those of the active project
      </label>
    </fieldset>
    {#if from.file && needsClashQuestion(from.file, rows)}
      <fieldset>
        <legend>A project “{from.name}” exists</legend>
        <label><input type="radio" bind:group={onClash} value="Copy" /> add as a copy</label>
        <label><input type="radio" bind:group={onClash} value="Replace" /> replace it</label>
      </fieldset>
    {/if}
    <button type="submit">Import</button>
    <button type="button" onclick={() => (importing = undefined)}>Cancel</button>
  </form>
{/snippet}

<section>
  <h2>Projects</h2>
  <p class="toolbar current">
    <span class="grow">Active project: <strong>{active ?? "none"}</strong></span>
    {#if active}
      <a class="button" href={exportUrl(active)} download>Export</a>
    {/if}
    <button type="button" onclick={refresh}>Refresh list</button>
  </p>

  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}

  {#if phone}
    <!-- @req FR-1205 -->
    <div class="projects">
      {#each rows as row (row.name)}
        <button
          type="button"
          class={["phonerow", { active: row.name === active }]}
          aria-label={`${row.name}, actions`}
          onclick={() => (chosen = row.name)}
        >
          <span class="words">{@render words(row)}</span>
          {#if row.name === active}<small>active</small>{/if}
          <span class="chev" aria-hidden="true">›</span>
        </button>
      {/each}
    </div>
  {:else}
    <ul class="list projects">
      {#each rows as row (row.name)}
        <li class={{ active: row.name === active }}>
          <div class="grow">
            {@render words(row)}
          </div>
          <div class="actions">
            {@render actions(row)}
          </div>
        </li>
      {/each}
    </ul>
  {/if}

  {#if importing && !phone}
    {@render importForm(importing)}
  {/if}

  <div class="toolbar tools">
    <label>
      Upload a project file
      <input type="file" accept=".json,application/json" onchange={upload} />
    </label>
    <form onsubmit={create}>
      <label>New project <input bind:value={newName} placeholder="name" /></label>
      <button type="submit" disabled={!newName.trim()}>Create</button>
    </form>
    <button type="button" onclick={addDemo}>Add demo venue</button>
    <form onsubmit={setFade}>
      <label>
        Switch fade (s)
        <input type="number" min="0" step="0.1" bind:value={fadeSeconds} />
      </label>
      <button type="submit">Set</button>
    </form>
  </div>

  {#if active && usedTypes.length > 0}
    <h3>Fixture types of this project</h3>
    <ul class="list types">
      {#each usedTypes as typeName (typeName)}
        <li>
          <span class="grow">{typeName}</span>
          <button type="button" onclick={() => send(addToLibraryMessage(active, typeName))}>
            Add to fixture library
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if phone && chosenRow}
  <!-- @req FR-1206 -->
  <PhoneSheet title={chosenRow.name} onclose={closeSheet}>
    {#if importing}
      {@render importForm(importing)}
    {:else}
      <div class="rowactions">{@render actions(chosenRow)}</div>
    {/if}
  </PhoneSheet>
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
  /* Shared tokens and base styles: app.css (ADR-0042).
     @req NFR-020: the 44 px touch areas of every control come from app.css. */
  .current {
    align-items: center;
    margin-bottom: var(--gap);
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .projects li {
    flex-wrap: wrap;
    padding-top: 4px;
    padding-bottom: 4px;
  }
  .projects li.active {
    box-shadow: inset 2px 0 0 var(--accent);
    background: var(--accent-bg);
  }
  .projects small {
    display: block;
    font-size: var(--fs-label);
  }
  .projects .actions button,
  .projects .actions .button,
  .types button {
    min-height: 24px;
    padding: 0 8px;
    font-size: var(--fs-small);
  }
  .rowactions {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .rowactions button,
  .rowactions .button {
    min-height: 48px;
  }
  /* Away from Switch, at the end (Q-621). */
  .rowactions .danger {
    margin-top: 16px;
  }
  .tools {
    margin-top: var(--pad);
  }
  .tools form {
    margin: 0;
  }
  form.callout {
    align-items: flex-start;
  }
  fieldset {
    margin: 0;
    padding: 4px 10px 6px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
  }
  legend {
    padding: 0 4px;
    font-size: var(--fs-label);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--muted);
  }
  h3 {
    width: 100%;
    margin: 0;
  }
  fieldset label {
    min-height: var(--row-h);
    flex-direction: row;
    align-items: center;
    gap: 8px;
    font-size: var(--fs);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
  }
</style>
