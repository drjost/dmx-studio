<script lang="ts">
  // The definitions of the show, and the editor of the chosen one
  // (ADR-0110, docs/prototypes/effects).
  import DefinitionEditor from "./DefinitionEditor.svelte";
  import Dialog from "./Dialog.svelte";
  import { untrack, type Snippet } from "svelte";
  import ViewBar, { type ViewAction, type ViewTabs } from "../components/ViewBar.svelte";
  import { freeName } from "../lib/effects";
  import { moveFolded } from "../lib/stepfold";
  import type { ScreenContext } from "../screens/context";
  import "./effects.css";

  let {
    ctx,
    openInstance,
    tabs,
    warnings,
  }: {
    ctx: ScreenContext;
    /** Shows an instance in the list, e.g. to choose its targets (FR-990). */
    openInstance: (name: string, panel: "menu" | "targets") => void;
    /** The sub-views of Effects, for the view bar. */
    tabs?: ViewTabs;
    /** The warnings below the view bar. */
    warnings?: Snippet;
  } = $props();

  const definitions = $derived(ctx.show.effects?.definitions ?? []);
  let selected = $state("");
  const definition = $derived(definitions.find((d) => d.name === selected) ?? definitions[0]);
  const names = $derived(definitions.map((d) => d.name));

  // A definition renamed on the server takes the choice and the test sliders
  // with it; a deleted one is told.
  // @req FR-999
  let told = $state("");
  // What was moved before this screen was opened is old news.
  let handled = untrack(() => ctx.effectMoved);
  $effect.pre(() => {
    const moved = ctx.effectMoved;
    if (!moved || moved === handled) return;
    handled = moved;
    untrack(() => {
      const { from, to } = moved;
      // @req FR-1002
      moveFolded(localStorage, from, to);
      if (to === null) told = `“${from}” was deleted.`;
      else {
        if (tested[from]) tested = { ...tested, [to]: tested[from] };
        if (selected === from || selected === "") selected = to;
        told = "";
      }
    });
  });

  // ---- the shared library (FR-821)
  let browsing = $state(false);
  function store() {
    if (!definition) return;
    told = `“${definition.name}” is stored in the library.`;
    ctx.send({ type: "SaveEffectToLibrary", name: definition.name });
  }
  function browse() {
    browsing = true;
    ctx.send({ type: "ListEffectLibrary" });
  }
  function copy(from: string) {
    const to = freeName(names, from);
    ctx.send({ type: "CopyEffectFromLibrary", name: from, to });
    selected = to;
    browsing = false;
  }

  // @req FR-845
  let discard: string | undefined = $state();
  function remove() {
    if (discard === undefined) return;
    ctx.send({ type: "DeleteEffectFromLibrary", name: discard, confirmed: true });
    discard = undefined;
  }

  // ---- create, copy, rename, delete (FR-800)
  type Action = "New" | "Copy" | "Rename" | "Delete";
  let action: Action | undefined = $state();
  let name = $state("");
  // The test sliders by definition; they move with a rename (FR-999).
  let tested: Record<string, Record<string, number>> = $state({});
  const users = $derived(
    (ctx.show.effects?.instances ?? []).filter((i) => i.definition === definition?.name),
  );
  function start(next: Action) {
    action = next;
    name =
      next === "New"
        ? freeName(names, "Effect")
        : next === "Copy"
          ? freeName(names, `${definition?.name} copy`)
          : (definition?.name ?? "");
  }
  function confirm(event: SubmitEvent) {
    event.preventDefault();
    const to = name.trim();
    const from = definition?.name ?? "";
    if (action === "Delete") {
      ctx.send({ type: "DeleteEffectDefinition", name: from, confirmed: true });
      selected = "";
    } else if (to) {
      if (action === "New") ctx.send({ type: "NewEffectDefinition", name: to });
      else if (action === "Copy") ctx.send({ type: "CopyEffectDefinition", from, to });
      else ctx.send({ type: "RenameEffectDefinition", from, to });
      selected = to;
    }
    action = undefined;
  }

  // @req FR-800, FR-821, FR-1100
  const rare: ViewAction[] = $derived(
    [
      { label: "Store in library", run: store },
      { label: "Rename", run: () => start("Rename") },
      { label: "Copy", run: () => start("Copy") },
      { label: "Delete", run: () => start("Delete") },
    ].map((a) => ({ ...a, disabled: definition === undefined })),
  );
</script>

<!-- @req FR-1081, FR-1090, FR-1100: the sub-views stand where In the show has them. -->
<ViewBar
  label="Effects"
  left={{ label: "Groups and fixtures", pressed: false, onToggle: () => {}, reserved: true }}
  {tabs}
  actions={[{ label: "From library", run: browse }]}
  primary={{ label: "+ New effect", run: () => start("New") }}
  menu={rare}
/>
{@render warnings?.()}

<!-- @req FR-800, FR-1100: the list of definitions is the left column. -->
<div class="defs">
  <nav aria-label="Effects">
    {#each definitions as d (d.name)}
      <button
        type="button"
        class={["fx-sb", "solid", { on: d.name === definition?.name }]}
        aria-current={d.name === definition?.name ? "true" : undefined}
        onclick={() => (selected = d.name)}
      >
        {d.name}
      </button>
    {/each}
  </nav>
  <div class="scroll">
    <div class="effects">
      {#if told}
        <p class="told" role="status">{told}</p>
      {/if}

      <!-- @req NFR-072 -->
      {#each ctx.show.refused_effects ?? [] as message, i (i)}
        <p class="warning" role="alert">⚠ {message}</p>
      {/each}

      {#if definition}
        {#key definition.name}
          {const values = $derived(tested[definition.name] ?? {})}
          <DefinitionEditor
            {ctx}
            {definition}
            {values}
            {openInstance}
            setValue={(input, value) =>
              (tested = { ...tested, [definition.name]: { ...values, [input]: value } })}
          />
        {/key}
      {:else}
        <p class="empty">
          No effect yet. An effect is built once from inputs, steps and outputs and then used on any
          group. Start with “+ New effect”.
        </p>
      {/if}
    </div>
  </div>
</div>

{#if browsing}
  <!-- @req FR-821 -->
  <Dialog
    title="Effect library"
    close={() => {
      browsing = false;
      discard = undefined;
    }}
  >
    <p>
      Effects stored on this server, for every show. A copy belongs to the show and changes on its
      own.
    </p>
    {#each ctx.effectLibrary ?? [] as entry (entry)}
      <div class="fx-row">
        <span class="fx-grow">{entry}</span>
        <button
          type="button"
          aria-label={`Copy ${entry} into the show`}
          onclick={() => copy(entry)}
        >
          Copy into show
        </button>
        <!-- @req FR-845 -->
        <button type="button" aria-label={`Delete ${entry}`} onclick={() => (discard = entry)}>
          Delete
        </button>
      </div>
      {#if discard === entry}
        <div class="fx-row" role="alert">
          <span class="fx-grow">Delete “{entry}” from the library? Shows keep their copies.</span>
          <button type="button" class="danger" onclick={remove}>Delete from library</button>
          <button type="button" onclick={() => (discard = undefined)}>Keep</button>
        </div>
      {/if}
    {:else}
      <p class="empty">
        The library is empty. “Store in library” in the ⋯ menu adds the chosen effect.
      </p>
    {/each}
  </Dialog>
{/if}

{#if action}
  <Dialog title={`${action} effect`} close={() => (action = undefined)}>
    <form onsubmit={confirm}>
      {#if action === "Delete"}
        <p>
          Delete “{definition?.name}”{users.length
            ? ` and its instances ${users.map((u) => u.name).join(", ")}`
            : ""}?
        </p>
      {:else}
        <label>
          Name
          <input bind:value={name} required />
        </label>
      {/if}
      <button type="submit" class={{ danger: action === "Delete" }}>{action}</button>
    </form>
  </Dialog>
{/if}

<style>
  .defs {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .scroll {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: auto;
    padding: 16px 0;
  }
  .effects {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 4px 44px 24px;
  }
  /* As wide as Groups and fixtures of In the show, so nothing jumps. */
  nav {
    flex: 0 0 200px;
    box-sizing: border-box;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 10px 24px;
    border-right: 1px solid var(--line);
    background: var(--surface);
  }
  nav button {
    flex: none;
    overflow: hidden;
    text-align: left;
    text-overflow: ellipsis;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .told {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }
  .warning {
    margin: 0;
    font-size: 13px;
    color: var(--warn-text);
  }
  .empty {
    max-width: 60ch;
    color: var(--muted);
  }
  /* The editor keeps its columns; a narrower window scrolls sideways. */
  @media (max-width: 1439px) {
    .effects {
      padding: 0 16px;
    }
  }
  /* Below the width of the side panels (FR-502) the list stands on top. */
  @media (max-width: 1279px) {
    .defs {
      flex-direction: column;
    }
    nav {
      flex: none;
      flex-direction: row;
      flex-wrap: wrap;
      max-height: 30%;
      padding: 8px 16px;
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }
  }
</style>
