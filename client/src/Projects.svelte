<script lang="ts">
  import { onMount } from "svelte";
  import type { State } from "./protocol/State";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { OnClash } from "./protocol/OnClash";
  import type { Outputs } from "./protocol/Outputs";
  import type { ProjectRow } from "./protocol/ProjectRow";
  import type { ProjectList } from "./lib/connection";
  import {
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
    uploadProject,
  } from "./lib/projects";

  let {
    show,
    projects,
    send,
  }: {
    show: State;
    projects: ProjectList | undefined;
    send: (message: ClientMessage) => void;
  } = $props();

  const rows: ProjectRow[] = $derived(projects?.projects ?? []);
  const active: string | null = $derived(projects?.active ?? show.project ?? null);

  let problem = $state("");
  let newName = $state("");
  let fadeSeconds = $state(3);
  let importing: ProjectRow | undefined = $state();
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

  // @req FR-159, FR-160
  function switchTo(name: string) {
    const message = switchProjectMessage(name, active, (q) => window.confirm(q));
    if (message) send(message);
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
    if (
      replacesActive &&
      !window.confirm(`Replace the active project "${row.name}"? The output fades to the file.`)
    ) {
      return;
    }
    send(importProjectMessage(row.file, outputs, clash));
    importing = undefined;
  }

  // @req FR-161
  function create(event: SubmitEvent) {
    event.preventDefault();
    if (!newName.trim()) return;
    send(createProjectMessage(newName));
    newName = "";
  }

  // @req FR-161
  function rename(name: string) {
    const to = window.prompt(`New name for the project "${name}"`, name);
    if (to && to.trim() && to.trim() !== name) send(renameProjectMessage(name, to));
  }

  // @req FR-161, FR-162
  function remove(name: string) {
    if (window.confirm(`Delete the project "${name}"? This cannot be undone.`)) {
      send(deleteProjectMessage(name));
    }
  }

  // @req FR-165
  function setFade(event: SubmitEvent) {
    event.preventDefault();
    send(switchFadeMessage(fadeSeconds));
  }
</script>

<section>
  <h2>Projects</h2>
  <p>
    Active project: <strong>{active ?? "none"}</strong>
    {#if active}
      <a class="button" href={exportUrl(active)} download>Export</a>
    {/if}
    <button type="button" onclick={refresh}>Refresh list</button>
  </p>

  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}

  <ul class="projects">
    {#each rows as row (row.name)}
      <li class={{ active: row.name === active }}>
        <div>
          <strong>{row.name}</strong>
          <small>
            {row.stored ? "on the server" : "file only"}{row.file ? ` · file ${row.file}` : ""}
          </small>
          {#if newerText(row)}<small>{newerText(row)}</small>{/if}
        </div>
        <div class="actions">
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
              <button type="button" onclick={() => remove(row.name)}>Delete</button>
            {/if}
          {/if}
        </div>
      </li>
    {/each}
  </ul>

  {#if importing}
    <form onsubmit={confirmImport}>
      <h3>Import {importing.file}</h3>
      <fieldset>
        <legend>Outputs</legend>
        <label>
          <input type="radio" bind:group={outputs} value="FromFile" /> those of the file
        </label>
        <label>
          <input type="radio" bind:group={outputs} value="FromActive" /> those of the active project
        </label>
      </fieldset>
      {#if importing.file && needsClashQuestion(importing.file, rows)}
        <fieldset>
          <legend>A project "{importing.name}" exists</legend>
          <label><input type="radio" bind:group={onClash} value="Copy" /> add as a copy</label>
          <label><input type="radio" bind:group={onClash} value="Replace" /> replace it</label>
        </fieldset>
      {/if}
      <button type="submit">Import</button>
      <button type="button" onclick={() => (importing = undefined)}>Cancel</button>
    </form>
  {/if}

  <div class="tools">
    <label>
      Upload a project file
      <input type="file" accept=".json,application/json" onchange={upload} />
    </label>
    <form onsubmit={create}>
      <label>New project <input bind:value={newName} placeholder="name" /></label>
      <button type="submit" disabled={!newName.trim()}>Create</button>
    </form>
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
    <ul class="types">
      {#each usedTypes as typeName (typeName)}
        <li>
          <span>{typeName}</span>
          <button type="button" onclick={() => send(addToLibraryMessage(active, typeName))}>
            Add to library
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .projects,
  .types {
    list-style: none;
    padding: 0;
    display: grid;
    gap: 0.5rem;
  }
  .projects li,
  .types li {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 0.5rem;
    padding: 0.25rem 0.5rem;
    background: #222;
    border-radius: 4px;
  }
  .projects li.active {
    outline: 2px solid #4af;
  }
  .projects small {
    display: block;
    opacity: 0.8;
  }
  .actions,
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: end;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: end;
    margin-top: 0.5rem;
  }
  fieldset {
    border: 1px solid #444;
  }
  h3 {
    width: 100%;
    margin: 0.5rem 0 0;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }
  fieldset label {
    flex-direction: row;
    align-items: center;
  }
  /* @req NFR-020 */
  input,
  button,
  .button {
    min-height: 44px;
    font-size: 1rem;
  }
  .button {
    display: inline-flex;
    align-items: center;
    padding: 0 0.75rem;
    background: #333;
    color: #eee;
    border-radius: 4px;
    text-decoration: none;
  }
  .problem {
    background: #622;
    padding: 0.5rem;
  }
</style>
