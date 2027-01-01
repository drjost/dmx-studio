<script lang="ts">
  // The editor of the chosen definition (ADR-0110, docs/prototypes/effects),
  // and what the effects tree does with definitions and the library.
  import DefinitionEditor from "./DefinitionEditor.svelte";
  import Dialog from "./Dialog.svelte";
  import { untrack } from "svelte";
  import { freeName } from "../lib/effects";
  import { messages } from "../lib/messages.svelte";
  import { moveFolded } from "../lib/stepfold";
  import type { ScreenContext } from "../screens/context";
  import type { NodeAction } from "./EffectsTree.svelte";
  import "./effects.css";

  let {
    ctx,
    shown,
    openInstance,
    select,
    moved,
    stepLibrary = false,
    closeStepLibrary = () => {},
  }: {
    ctx: ScreenContext;
    /** The definition whose editor is shown; `undefined` shows none. */
    shown: string | undefined;
    /** Shows an instance in the list, e.g. to choose its targets (FR-990). */
    openInstance: (name: string, panel: "menu" | "targets") => void;
    /** Selects a new definition in the tree. */
    select: (name: string) => void;
    /** A definition was renamed or, with `to` null, deleted. */
    moved: (from: string, to: string | null) => void;
    stepLibrary?: boolean;
    closeStepLibrary?: () => void;
  } = $props();

  const definitions = $derived(ctx.show.effects?.definitions ?? []);
  const definition = $derived(
    shown === undefined ? undefined : (definitions.find((d) => d.name === shown) ?? definitions[0]),
  );
  /** The definition that an action of the tree works on. */
  let target = $state("");
  const names = $derived(definitions.map((d) => d.name));
  let pending: string[] = $state([]);
  // A server answer claims a pending name; a later deletion frees it again.
  $effect(() => {
    const received = names;
    pending = untrack(() => pending.filter((name) => !received.includes(name)));
  });

  // A definition renamed on the server takes the choice and the test sliders
  // with it; a deleted one is told.
  // @req FR-999
  // What was moved before this screen was opened is old news.
  let handled = untrack(() => ctx.effectMoved);
  $effect.pre(() => {
    const change = ctx.effectMoved;
    if (!change || change === handled) return;
    handled = change;
    untrack(() => {
      const { from, to } = change;
      // @req FR-1002
      moveFolded(localStorage, from, to);
      if (to === null) messages.confirm(`“${from}” was deleted.`);
      else if (tested[from]) tested = { ...tested, [to]: tested[from] };
      moved(from, to);
    });
  });

  // ---- the shared library (FR-821)
  let browsing = $state(false);
  function store(name: string) {
    messages.confirm(`“${name}” is stored in the library.`);
    ctx.send({ type: "SaveEffectToLibrary", name });
  }
  // @req FR-1295
  export function browse() {
    browsing = true;
    ctx.send({ type: "ListEffectLibrary" });
  }
  function copy(from: string) {
    const to = freeName(names, from);
    ctx.send({ type: "CopyEffectFromLibrary", name: from, to });
    added(to);
    select(to);
    browsing = false;
  }

  // @req FR-1615
  const added = (definition: string) => messages.confirm(`Definition “${definition}” added.`);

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
    (ctx.show.effects?.instances ?? []).filter((i) => i.definition === target),
  );
  function start(next: Action, on = "") {
    action = next;
    target = on;
    name =
      next === "New"
        ? freeName(names, "Effect")
        : next === "Copy"
          ? freeName(names, `${on} copy`)
          : on;
  }
  // @req FR-800, FR-821, FR-1295, FR-1296, FR-1628
  export function newEffect() {
    let number = 1;
    while (names.includes(`Effect ${number}`) || pending.includes(`Effect ${number}`)) number++;
    const to = `Effect ${number}`;
    pending = [...pending, to];
    ctx.send({ type: "NewEffectDefinition", name: to });
    added(to);
    select(to);
  }
  export function run(chosen: NodeAction, on: string) {
    if (chosen === "Store in library") store(on);
    else start(chosen, on);
  }
  function confirm(event: SubmitEvent) {
    event.preventDefault();
    const to = name.trim();
    const from = target;
    if (action === "Delete") {
      ctx.send({ type: "DeleteEffectDefinition", name: from, confirmed: true });
    } else if (to) {
      if (action === "New") ctx.send({ type: "NewEffectDefinition", name: to });
      else if (action === "Copy") ctx.send({ type: "CopyEffectDefinition", from, to });
      else ctx.send({ type: "RenameEffectDefinition", from, to });
      if (action !== "Rename") added(to);
      // A rename of another effect keeps what is shown.
      if (action !== "Rename" || from === shown) select(to);
    }
    action = undefined;
  }
</script>

{#if shown !== undefined}
  <!-- @req FR-1297 -->
  <div class="scroll">
    <div class="effects">
      {#if definition}
        {#key definition.name}
          {const values = $derived(tested[definition.name] ?? {})}
          <DefinitionEditor
            {ctx}
            {definition}
            {values}
            {openInstance}
            openLibrary={stepLibrary}
            closeLibrary={closeStepLibrary}
            setValue={(input, value) =>
              (tested = { ...tested, [definition.name]: { ...values, [input]: value } })}
          />
        {/key}
      {:else}
        <p class="empty">
          No definition yet. A definition is built once from inputs, steps and outputs and then used
          on any group. Start with “+ New definition”.
        </p>
      {/if}
    </div>
  </div>
{/if}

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
      Definitions stored on this server for every project. A copy belongs to the project and changes
      on its own.
    </p>
    {#each ctx.effectLibrary ?? [] as entry (entry)}
      <div class="fx-row">
        <span class="fx-grow">{entry}</span>
        <button
          type="button"
          aria-label={`Copy ${entry} into the project`}
          onclick={() => copy(entry)}
        >
          Copy into project
        </button>
        <!-- @req FR-845 -->
        <button
          type="button"
          class="danger"
          aria-label={`Delete ${entry}`}
          onclick={() => (discard = entry)}
        >
          Delete
        </button>
      </div>
      {#if discard === entry}
        <div class="fx-row" role="alert">
          <span class="fx-grow">
            Delete “{entry}” from the library? Projects keep their copies.
          </span>
          <button type="button" class="danger solid" onclick={remove}>Delete from library</button>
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
  <Dialog title={`${action} definition`} close={() => (action = undefined)}>
    <form onsubmit={confirm}>
      {#if action === "Delete"}
        <p>
          Delete “{target}”{users.length
            ? ` and its effects ${users.map((u) => u.name).join(", ")}`
            : ""}?
        </p>
      {:else}
        <label>
          Name
          <input bind:value={name} required />
        </label>
      {/if}
      <button type="submit" class={{ danger: action === "Delete", solid: action === "Delete" }}>
        {action}
      </button>
    </form>
  </Dialog>
{/if}

<style>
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
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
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
</style>
