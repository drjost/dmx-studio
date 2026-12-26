<script lang="ts">
  // Effects: the definitions of the show, and the editor of the chosen one
  // (ADR-0110, docs/prototypes/effects).
  import DefinitionEditor from "../effects/DefinitionEditor.svelte";
  import Dialog from "../effects/Dialog.svelte";
  import { untrack } from "svelte";
  import { FLASH_WARNING, freeName, runningInstances } from "../lib/effects";
  import type { ScreenContext } from "./context";
  import "../effects/effects.css";

  let { ctx }: { ctx: ScreenContext } = $props();

  const definitions = $derived(ctx.show.effects?.definitions ?? []);
  let selected = $state("");
  const definition = $derived(definitions.find((d) => d.name === selected) ?? definitions[0]);
  const names = $derived(definitions.map((d) => d.name));
  // @req FR-835
  const running = $derived(runningInstances(ctx.show));

  // A definition renamed on the server takes the choice and the test sliders
  // with it; a deleted one is told.
  // @req FR-812
  let told = $state("");
  // What was moved before this screen was opened is old news.
  let handled = untrack(() => ctx.effectMoved);
  $effect.pre(() => {
    const moved = ctx.effectMoved;
    if (!moved || moved === handled) return;
    handled = moved;
    untrack(() => {
      const { from, to } = moved;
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
  // The test sliders by definition; they move with a rename (FR-812).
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
</script>

<!-- @req FR-800 -->
<div class="effects">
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
    <button type="button" class="fx-sb" onclick={() => start("New")}>+ New effect</button>
    <!-- @req FR-821 -->
    <button type="button" class="fx-sb" onclick={browse}>From library</button>
    <span class="fx-grow"></span>
    {#if definition}
      <button type="button" class="fx-sb" onclick={store}>Store in library</button>
      <button type="button" class="fx-sb" onclick={() => start("Rename")}>Rename</button>
      <button type="button" class="fx-sb" onclick={() => start("Copy")}>Copy</button>
      <button type="button" class="fx-sb" onclick={() => start("Delete")}>Delete</button>
    {/if}
  </nav>
  {#if told}
    <p class="told" role="status">{told}</p>
  {/if}

  <!-- @req NFR-072 -->
  {#each ctx.show.refused_effects ?? [] as message, i (i)}
    <p class="warning" role="alert">⚠ {message}</p>
  {/each}

  <!-- @req FR-835 -->
  <section class="running" aria-label="Running effects">
    <b>Running effects</b>
    {#each running as r (r.name)}
      <span class="one">
        {r.name} <em>{r.group}</em>
        <button
          type="button"
          class="fx-sb"
          aria-label={`Stop ${r.name}`}
          onclick={() => ctx.send({ type: "StopEffect", name: r.name })}
        >
          Stop
        </button>
      </span>
    {:else}
      <span class="none">none</span>
    {/each}
    <span class="fx-grow"></span>
    <button type="button" class="fx-sb" onclick={() => ctx.send({ type: "StopAllEffects" })}>
      Stop all effects
    </button>
  </section>
  <!-- @req FR-838 -->
  {#each ctx.show.flashing_effects ?? [] as flashing (flashing)}
    <p class="warning" role="alert">⚠ {flashing}: {FLASH_WARNING}</p>
  {/each}

  {#if definition}
    {#key definition.name}
      {const values = $derived(tested[definition.name] ?? {})}
      <DefinitionEditor
        {ctx}
        {definition}
        {values}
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
      <p class="empty">The library is empty. “Store in library” adds the chosen effect.</p>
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
  .effects {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 4px 44px 24px;
  }
  nav {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    width: min(1320px, 100%);
  }
  .running {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    width: min(1320px, 100%);
  }
  .one {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .running em,
  .none {
    color: var(--muted);
    font-style: normal;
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
      padding: 0;
    }
  }
</style>
