<script lang="ts">
  // The fixture library as a tree of manufacturer, fixture type and mode
  // (US-130): a click on a mode queues one fixture, a drag puts one into a
  // group of the patch (FR-302, FR-312).
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { FixtureType } from "../../protocol/FixtureType";
  import type { Found } from "../../protocol/Found";
  import type { State } from "../../protocol/State";
  import { modeChoices, sourceText } from "../../lib/fixtures";
  import { FIXTURE_FILE_TYPES, importFixtureFile } from "../../lib/imports";
  import {
    libraryEntries,
    libraryTree,
    queuedOf,
    type LibraryEntry,
    type Queued,
  } from "../../lib/setup";

  let {
    show,
    send,
    found,
    manufacturers,
    opened,
    queue,
    onqueue,
    titled = true,
  }: {
    show: State;
    send: (message: ClientMessage) => void;
    found: Found | undefined;
    manufacturers: string[];
    opened: FixtureType | undefined;
    queue: Queued[];
    onqueue: (entry: Queued) => void;
    /** Whether the heading "Library" stands above the search (not in a drawer). */
    titled?: boolean;
  } = $props();

  let text = $state("");
  /** Opened manufacturers and fixture types, by name and "manufacturer/name". */
  let open = $state(new Set<string>());
  /** The fixture types of each opened manufacturer, as the library answered. */
  let byManufacturer = $state(new Map<string, Found["types"]>());
  /** Manufacturers asked for and not answered yet. */
  const asked = new Set<string>();
  /** The fixture type whose channel functions are shown (FR-174). */
  let info: string | undefined = $state();

  /** The outcome of the last import of a fixture file. */
  let imported: { ok: boolean; message: string } | undefined = $state();

  $effect(() => {
    send({ type: "ListManufacturers" });
  });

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
      // Opened manufacturers are asked again, so that the new type shows.
      byManufacturer = new Map();
      for (const name of open) {
        if (manufacturers.includes(name)) {
          asked.add(name);
          send({ type: "LibraryManufacturer", name });
        }
      }
      search();
    }
  }

  // @req FR-172
  // An answer for the manufacturer last opened fills its branch.
  $effect(() => {
    const answer = found;
    const name = answer?.types[0]?.key.manufacturer;
    if (!answer || name === undefined || !asked.has(name)) return;
    if (answer.types.every((t) => t.key.manufacturer === name)) {
      asked.delete(name);
      byManufacturer = new Map(byManufacturer).set(name, answer.types);
    }
  });

  // @req FR-171, FR-301
  function search() {
    if (text.trim() !== "") send({ type: "SearchLibrary", text: text.trim() });
  }

  function toggle(id: string) {
    const next = new Set(open);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    open = next;
  }

  // @req FR-300
  function toggleManufacturer(name: string) {
    toggle(name);
    if (open.has(name) && !byManufacturer.has(name) && manufacturers.includes(name)) {
      asked.add(name);
      send({ type: "LibraryManufacturer", name });
    }
  }

  const searching = $derived(text.trim() !== "");
  const entries = $derived.by((): LibraryEntry[] => {
    if (searching) return libraryEntries(found, show.fixture_types);
    const cached = [...byManufacturer.values()].flat();
    return libraryEntries({ types: cached, more: false }, show.fixture_types);
  });
  const tree = $derived.by(() => {
    const branches = libraryTree(entries, text);
    if (searching) return branches;
    // Manufacturers not opened yet are listed without their types.
    const names = new Set(branches.map((b) => b.name));
    const rest = manufacturers.filter((m) => !names.has(m)).map((name) => ({ name, types: [] }));
    return [...branches, ...rest].sort((a, b) => a.name.localeCompare(b.name));
  });
  const typeId = (t: LibraryEntry) => `${t.manufacturer}/${t.name}`;
  // @req FR-301
  const isOpen = (id: string) => searching || open.has(id);

  function entryOf(t: LibraryEntry, mode: { name: string; channels: number }): Queued {
    return { key: t.key, typeName: t.name, mode: mode.name, channels: mode.channels };
  }

  // @req FR-312
  function dragMode(event: DragEvent, entry: Queued) {
    event.dataTransfer?.setData("application/x-dmx-mode", JSON.stringify(entry));
    if (event.dataTransfer) event.dataTransfer.effectAllowed = "copy";
  }

  // @req FR-174, FR-175
  function showInfo(t: LibraryEntry) {
    const id = typeId(t);
    info = info === id ? undefined : id;
    if (info && t.key) send({ type: "OpenFixtureType", key: t.key });
  }
  const infoType = $derived.by(() => {
    if (!info) return undefined;
    const own = show.fixture_types.find((t) => `${t.manufacturer}/${t.name}` === info);
    if (own) return own;
    return opened && `${opened.manufacturer}/${opened.name}` === info ? opened : undefined;
  });
</script>

<div class="library">
  <div class="head">
    {#if titled}
      <div class="title">
        <h2>Library</h2>
        <span class="hint">Press to queue · drag to a group</span>
      </div>
    {/if}
    <label class="search">
      <svg
        width="16"
        height="16"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        aria-hidden="true"
      >
        <circle cx="11" cy="11" r="7"></circle><path d="M21 21l-4.3-4.3"></path>
      </svg>
      <input
        type="search"
        placeholder="Search manufacturer or fixture"
        aria-label="Search the library"
        bind:value={text}
        oninput={search}
      />
    </label>
  </div>
  <div class="scroll">
    {#if searching && found && tree.length === 0}
      <p class="empty">No fixture type matches.</p>
    {/if}
    <ul class="tree" aria-label="Fixture library">
      {#each tree as m (m.name)}
        <li>
          <button
            type="button"
            class="branch"
            aria-expanded={isOpen(m.name)}
            onclick={() => toggleManufacturer(m.name)}
          >
            <span class="chevron" aria-hidden="true">{isOpen(m.name) ? "▾" : "▸"}</span>
            <span class="grow">{m.name}</span>
            {#if m.types.length > 0}<span class="meta">{m.types.length}</span>{/if}
          </button>
          {#if isOpen(m.name)}
            <ul>
              {#each m.types as t (typeId(t))}
                <li>
                  <div class="type">
                    <button
                      type="button"
                      class="branch"
                      aria-expanded={isOpen(typeId(t))}
                      onclick={() => toggle(typeId(t))}
                    >
                      <span class="chevron" aria-hidden="true">
                        {isOpen(typeId(t)) ? "▾" : "▸"}
                      </span>
                      <span class="grow">{t.name}</span>
                      {#if t.key === null}<span class="meta">project</span>{/if}
                    </button>
                    <button
                      type="button"
                      class="info"
                      aria-label={`Channels of ${t.name}`}
                      aria-pressed={info === typeId(t)}
                      onclick={() => showInfo(t)}
                    >
                      i
                    </button>
                  </div>
                  {#if isOpen(typeId(t))}
                    <ul>
                      {#each t.modes as mode (mode.name)}
                        {const entry = $derived(entryOf(t, mode))}
                        {const count = $derived(queuedOf(queue, t.key, t.name, mode.name))}
                        <li>
                          <!-- @req FR-302, FR-312 -->
                          <button
                            type="button"
                            class="mode"
                            draggable="true"
                            ondragstart={(e) => dragMode(e, entry)}
                            onclick={() => onqueue(entry)}
                          >
                            <svg
                              width="14"
                              height="14"
                              viewBox="0 0 24 24"
                              fill="none"
                              stroke="currentColor"
                              stroke-width="2.5"
                              aria-hidden="true"
                            >
                              <path d="M12 5v14M5 12h14"></path>
                            </svg>
                            <span class="grow">{mode.name}</span>
                            <span class="meta mono">{mode.channels} ch</span>
                            {#if count > 0}<span class="count">{count}</span>{/if}
                          </button>
                        </li>
                      {/each}
                    </ul>
                  {/if}
                  {#if info === typeId(t)}
                    <div class="details">
                      {#if infoType}
                        <p class="hint">{sourceText(infoType)}</p>
                        {#each modeChoices(infoType) as choice (choice.name)}
                          <p class="hint">
                            <strong>{choice.name}</strong>: {choice.functions.join(", ")}
                          </p>
                        {/each}
                      {:else}
                        <p class="hint">Loading…</p>
                      {/if}
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
    {#if searching && found?.more}
      <p class="hint">More fixture types match; type more of the name.</p>
    {/if}
    <!-- @req FR-021, FR-022, FR-023, FR-024, FR-025 -->
    <label class="import">
      Import a fixture file (Open Fixture Library, GDTF, QLC+, DMXControl 3)
      <input type="file" accept={FIXTURE_FILE_TYPES} onchange={importFile} />
    </label>
    {#if imported}
      <p class={imported.ok ? "hint" : "problem"} role="status">{imported.message}</p>
    {/if}
  </div>
</div>

<style>
  .library {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    flex: 1;
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 14px 10px;
  }
  .title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
  }
  .title h2 {
    margin: 0;
  }
  .search {
    flex-direction: row;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    box-sizing: border-box;
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--muted);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    outline: 0;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 8px 8px;
    display: flex;
    flex-direction: column;
    gap: var(--gap);
  }
  .tree,
  .tree ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .tree ul ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 2px 0 6px 52px;
  }
  .branch {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 40px;
    justify-content: flex-start;
    text-align: left;
    background: transparent;
    border: 0;
    border-radius: 6px;
    color: var(--text);
    padding: 0 8px;
    font-size: var(--fs);
    font-weight: 600;
  }
  .tree ul .branch {
    min-height: 38px;
    padding-left: 30px;
    font-weight: 400;
  }
  .tree ul .type .branch {
    padding-left: 30px;
  }
  .branch:hover {
    background: var(--surface-3);
  }
  .mode {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 36px;
    justify-content: flex-start;
    text-align: left;
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 6px;
    color: var(--text);
    padding: 0 10px;
    font-size: 13px;
    font-weight: 400;
    cursor: grab;
  }
  .mode svg {
    color: var(--accent-text);
  }
  .mode:hover {
    background: var(--surface-3);
  }
  .grow {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 400;
  }
  .chevron {
    width: 14px;
    color: var(--muted);
  }
  .count {
    min-width: 22px;
    height: 22px;
    box-sizing: border-box;
    padding: 0 6px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 11px;
    background: var(--accent-bg);
    color: var(--accent-text);
    font-weight: 700;
    font-size: var(--fs-small);
  }
  .type {
    display: flex;
    align-items: center;
  }
  .info {
    flex: 0 0 auto;
    min-width: 28px;
    min-height: 28px;
    padding: 0;
    border-radius: 14px;
    color: var(--muted);
  }
  .details {
    padding: 4px 6px 6px 30px;
  }
  .details p {
    justify-content: flex-start;
  }
  .import input {
    max-width: 100%;
  }
</style>
