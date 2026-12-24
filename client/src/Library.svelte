<script lang="ts">
  // The fixture library sheet in Patch (US-080, US-081): search, browse by
  // manufacturer, open a type and add it to the project.
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { FixtureType } from "./protocol/FixtureType";
  import type { FixtureKey } from "./protocol/FixtureKey";
  import type { Found } from "./protocol/Found";
  import type { State } from "./protocol/State";
  import { modeChoices, noMatchText, sourceText, typeLabel } from "./lib/fixtures";
  import { FIXTURE_FILE_TYPES, importFixtureFile } from "./lib/imports";

  let {
    show,
    send,
    found,
    manufacturers,
    opened,
    onchoose,
    onclose,
    panel = "sheet",
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    /** The last answer to a search or a manufacturer. */
    found: Found | undefined;
    manufacturers: string[];
    /** The last fixture type opened from the library. */
    opened: FixtureType | undefined;
    /** Called with the chosen type and mode; `key` is null for a project type. */
    onchoose: (fixtureType: FixtureType, mode: string, key: FixtureKey | null) => void;
    onclose: () => void;
    /** Bottom sheet, drawer over the workspace or panel beside it (FR-502). */
    panel?: "sheet" | "drawer" | "side";
  } = $props();

  let text = $state("");
  let manufacturer = $state("");
  /** The type shown in detail, and whether it is one of the project. */
  let chosen: { type: FixtureType; own: boolean } | undefined = $state();
  let waiting = $state(false);
  /** The outcome of the last import of a fixture file. */
  let imported: { ok: boolean; message: string } | undefined = $state();

  $effect(() => {
    send({ type: "ListManufacturers" });
  });

  // An opened type replaces the list once the server answers.
  $effect(() => {
    if (opened && waiting) {
      chosen = { type: opened, own: false };
      waiting = false;
    }
  });

  // @req FR-171
  function search() {
    manufacturer = "";
    if (text.trim() === "") return;
    send({ type: "SearchLibrary", text: text.trim() });
  }

  // @req FR-172
  function browse() {
    text = "";
    if (manufacturer) send({ type: "LibraryManufacturer", name: manufacturer });
  }

  // @req FR-174
  function open(key: FixtureKey) {
    waiting = true;
    send({ type: "OpenFixtureType", key });
  }

  // @req FR-021, FR-022, FR-023, FR-024, FR-025
  async function importFile(event: Event) {
    const input = event.target as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    const result = await importFixtureFile(file, (url, init) => fetch(url, init));
    imported = { ok: result.imported, message: result.message };
    input.value = "";
    if (result.imported) {
      send({ type: "ListManufacturers" });
      if (text.trim() !== "") search();
      else browse();
    }
  }

  function choose(mode: string) {
    if (!chosen) return;
    const { manufacturer, name, version, changed } = chosen.type;
    onchoose(chosen.type, mode, chosen.own ? null : { manufacturer, name, version, changed });
  }

  const listed = $derived(found?.types ?? []);
  const keys = $derived(listed.map((t) => t.key));
  const none = $derived(noMatchText(listed));
  const asking = $derived(text.trim() !== "" || manufacturer !== "");
</script>

<!-- @req FR-502 -->
{#if panel !== "side"}
  <div class="backdrop" role="presentation" onclick={onclose}></div>
{/if}
<div
  class={["sheet", panel]}
  role="dialog"
  aria-modal={panel !== "side"}
  aria-labelledby="library-title"
>
  <div class="heading">
    <h2 id="library-title">Fixture library</h2>
    <button type="button" onclick={onclose}>Close</button>
  </div>

  {#if chosen}
    <!-- @req FR-174, FR-175 -->
    <h3>{chosen.type.manufacturer} {typeLabel(chosen.type, [chosen.type])}</h3>
    {#if chosen.type.version}<p class="hint">Version {chosen.type.version}</p>{/if}
    <p class="hint">{sourceText(chosen.type)}</p>
    <ul class="list">
      {#each modeChoices(chosen.type) as m (m.name)}
        <li>
          <span class="grow">
            {m.name} · {m.channels} channel{m.channels === 1 ? "" : "s"}
            <small class="functions">{m.functions.join(", ")}</small>
          </span>
          <button type="button" class="primary" onclick={() => choose(m.name)}>
            Add to project
          </button>
        </li>
      {/each}
    </ul>
    <div class="actions">
      <button type="button" onclick={() => (chosen = undefined)}>Back</button>
    </div>
  {:else}
    <form
      class="toolbar"
      onsubmit={(e) => {
        e.preventDefault();
        search();
      }}
    >
      <label class="wide">
        Search
        <input
          type="search"
          bind:value={text}
          oninput={search}
          placeholder="manufacturer, name or version"
        />
      </label>
      <label class="wide">
        Manufacturer
        <select bind:value={manufacturer} onchange={browse}>
          <option value="">all</option>
          {#each manufacturers as name (name)}
            <option value={name}>{name}</option>
          {/each}
        </select>
      </label>
    </form>

    <!-- @req FR-021, FR-022, FR-023, FR-024, FR-025 -->
    <div class="toolbar">
      <label class="wide">
        Import a fixture file (Open Fixture Library, GDTF, QLC+, DMXControl 3)
        <input type="file" accept={FIXTURE_FILE_TYPES} onchange={importFile} />
      </label>
    </div>
    {#if imported}
      <p class={imported.ok ? "hint" : "problem"} role="status">{imported.message}</p>
    {/if}

    {#if !asking && show.fixture_types.length > 0}
      <h3>In this project</h3>
      <ul class="list">
        {#each show.fixture_types as t (`${t.manufacturer}/${t.name}/${t.version}/${t.changed}`)}
          <li>
            <button type="button" class="row" onclick={() => (chosen = { type: t, own: true })}>
              <span class="grow">{typeLabel(t, show.fixture_types)}</span>
              <span class="meta">{t.manufacturer}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if asking && found}
      {#if none}
        <p class="empty">{none}</p>
      {:else}
        <ul class="list">
          {#each listed as t (`${t.key.manufacturer}/${t.key.name}/${t.key.version}/${t.key.changed}`)}
            <li>
              <button type="button" class="row" onclick={() => open(t.key)}>
                <span class="grow">{typeLabel(t.key, keys)}</span>
                <span class="meta">
                  {t.key.manufacturer} · {t.modes.length} mode{t.modes.length === 1 ? "" : "s"}
                </span>
              </button>
            </li>
          {/each}
        </ul>
        {#if found.more}
          <p class="hint">More fixture types match; type more of the name.</p>
        {/if}
      {/if}
    {/if}
  {/if}
</div>

<style>
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
  }
  .wide {
    flex: 1 1 12em;
  }
  .row {
    display: flex;
    width: 100%;
    gap: var(--gap);
    align-items: center;
    text-align: left;
    background: none;
    border: 0;
    padding: 0;
    min-height: var(--row-h);
    color: inherit;
  }
  .functions {
    display: block;
    color: var(--muted);
    font-size: var(--fs-label);
  }
</style>
