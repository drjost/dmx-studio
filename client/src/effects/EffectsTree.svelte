<script lang="ts" module>
  /** What the main area of Effects shows. */
  export type Selection =
    | { kind: "all" }
    | { kind: "definition"; name: string }
    | { kind: "instance"; name: string; definition: string };

  export type NodeAction = "Rename" | "Copy" | "Store in library" | "Delete";
  const ACTIONS: NodeAction[] = ["Rename", "Copy", "Store in library", "Delete"];
</script>

<script lang="ts">
  // The tree of Effects (ADR-0137): one node per definition, its instances
  // below it, each with its play/pause button.
  import { targetsText } from "../lib/effects";
  import { tick, untrack } from "svelte";
  import type { ScreenContext } from "../screens/context";

  let {
    ctx,
    selection,
    find,
    folded,
    onFold,
    onSelect,
    onNew,
    onAction,
    onCopyLibrary,
    onDeleteLibrary,
  }: {
    ctx: ScreenContext;
    selection: Selection;
    /** The text of the search field of the view bar. */
    find: string;
    /** The definitions whose instances are hidden. */
    folded: Record<string, boolean>;
    onFold: (definition: string, folded: boolean) => void;
    onSelect: (selection: Selection) => void;
    /** "+" on an effect node. */
    onNew: (definition: string) => void;
    onAction: (action: NodeAction, definition: string) => void;
    onCopyLibrary: (name: string) => void;
    onDeleteLibrary: (name: string) => void;
  } = $props();

  const show = $derived(ctx.show);
  const running = $derived(new Set(show.running_effects ?? []));
  const text = $derived(find.trim().toLowerCase());
  const holds = (value: string) => value.toLowerCase().includes(text);
  // @req FR-1625
  const library = $derived((ctx.effectLibrary ?? []).filter(holds));
  const connected = $derived(ctx.connected);
  $effect(() => {
    if (connected) untrack(() => ctx.send({ type: "ListEffectLibrary" }));
  });

  // @req FR-1291, FR-1302
  const nodes = $derived(
    (show.effects?.definitions ?? [])
      .map((definition) => {
        const all = (show.effects?.instances ?? []).filter((i) => i.definition === definition.name);
        const listed = text ? all.filter((i) => holds(i.name) || holds(targetsText(show, i))) : all;
        return {
          name: definition.name,
          all,
          listed,
          found: !text || holds(definition.name) || listed.length > 0,
          open: text ? listed.length > 0 : !folded[definition.name],
          on: all.some((i) => running.has(i.name)),
        };
      })
      .filter((node) => node.found),
  );

  // @req FR-991, FR-1292, FR-1627
  const toggle = (name: string) =>
    ctx.send({ type: running.has(name) ? "StopEffect" : "StartEffect", name });

  // @req FR-1293
  function toggleAll(instances: { name: string }[]) {
    const on = instances.filter((i) => running.has(i.name));
    for (const { name } of on.length ? on : instances) {
      ctx.send({ type: on.length ? "StopEffect" : "StartEffect", name });
    }
  }

  // ---- the ⋯ menu of a node
  // @req FR-1296
  let menu = $state("");
  let libraryMenu = $state("");
  let discard = $state("");
  function choose(action: NodeAction, definition: string) {
    menu = "";
    onAction(action, definition);
  }
  function outside(event: PointerEvent) {
    if (!(event.target as Element).closest(".more")) {
      menu = "";
      libraryMenu = "";
    }
  }
  // ---- the delete question of the library, below its entry
  let nav: HTMLElement;
  const entryMenu = (name: string | undefined) =>
    [...nav.querySelectorAll<HTMLElement>("[data-library]")]
      .find((entry) => entry.dataset.library === name)
      ?.querySelector<HTMLElement>('[aria-haspopup="menu"]');
  // @req FR-1625
  function ask(name: string) {
    libraryMenu = "";
    discard = name;
    void tick().then(() => nav.querySelector<HTMLElement>(".keep")?.focus());
  }
  // @req FR-1625
  function keep() {
    entryMenu(discard)?.focus();
    discard = "";
  }
  // @req FR-1625
  function remove() {
    // The entry goes, so the focus moves to the one beside it.
    const place = library.indexOf(discard);
    const beside = entryMenu(library[place + 1] ?? library[place - 1]);
    (beside ?? nav.querySelector<HTMLElement>(".every"))?.focus();
    onDeleteLibrary(discard);
    discard = "";
  }

  // @req FR-1626, FR-1628: a definition chosen elsewhere is scrolled into view.
  const opened = $derived(selection.kind === "definition" ? selection.name : undefined);
  $effect(() => {
    if (opened === undefined) return;
    void tick().then(() => nav?.querySelector(".node.on")?.scrollIntoView?.({ block: "nearest" }));
  });
</script>

<svelte:window
  onpointerdown={outside}
  onkeydown={(e) => {
    if (e.key === "Escape") {
      menu = "";
      libraryMenu = "";
    }
  }}
/>

{#snippet icon(on: boolean)}
  <svg aria-hidden="true" width="10" height="10" viewBox="0 0 12 12" fill="currentColor">
    <path d={on ? "M2 2H5V10H2ZM7 2H10V10H7Z" : "M3 1L11 6L3 11Z"} />
  </svg>
{/snippet}

<nav aria-label="Definitions and effects" bind:this={nav}>
  <!-- @req FR-1299 -->
  <button
    type="button"
    class={["pick", "every", { on: selection.kind === "all" }]}
    aria-current={selection.kind === "all" ? "true" : undefined}
    onclick={() => onSelect({ kind: "all" })}
  >
    All effects
  </button>
  <ul class="scroll">
    <!-- @req FR-1625 -->
    <li aria-label="In this project">
      <div class="branch">In this project</div>
      <ul>
        {#each nodes as node (node.name)}
          {const on = $derived(selection.kind === "definition" && selection.name === node.name)}
          <li data-effect={node.name}>
            <div class={["node", { on }]}>
              <button
                type="button"
                class="fold"
                aria-expanded={node.open}
                aria-label={`${node.open ? "Fold" : "Unfold"} ${node.name}`}
                onclick={() => onFold(node.name, node.open)}
              >
                {node.open ? "▾" : "▸"}
              </button>
              <button
                type="button"
                class={["run", { running: node.on }]}
                aria-label={`${node.on ? "Stop" : "Start"} all effects of ${node.name}`}
                disabled={!node.all.length}
                onclick={() => toggleAll(node.all)}
              >
                {@render icon(node.on)}
              </button>
              <!-- @req FR-1297 -->
              <button
                type="button"
                class="pick"
                aria-current={on ? "true" : undefined}
                onclick={() => onSelect({ kind: "definition", name: node.name })}
              >
                <b>{node.name}</b>
                <small>{node.all.length}</small>
              </button>
              <span class="more">
                <button
                  type="button"
                  class="small"
                  aria-label={`More for ${node.name}`}
                  aria-haspopup="menu"
                  aria-expanded={menu === node.name}
                  onclick={() => (menu = menu === node.name ? "" : node.name)}
                >
                  ⋯
                </button>
                {#if menu === node.name}
                  <div class="pop" role="menu">
                    {#each ACTIONS as action (action)}
                      <button
                        type="button"
                        role="menuitem"
                        class={{ danger: action === "Delete" }}
                        onclick={() => choose(action, node.name)}
                      >
                        {action}
                      </button>
                    {/each}
                  </div>
                {/if}
              </span>
              <!-- @req FR-1294 -->
              <button
                type="button"
                class="small add"
                aria-label={`New effect of ${node.name}`}
                onclick={() => onNew(node.name)}
              >
                +
              </button>
            </div>
            {#if node.open}
              <ul>
                {#each node.listed as instance (instance.name)}
                  {const chosen = $derived(
                    selection.kind === "instance" && selection.name === instance.name,
                  )}
                  {const on = $derived(running.has(instance.name))}
                  <li
                    class={["instance", { on: chosen, muted: instance.muted }]}
                    data-instance={instance.name}
                    aria-current={chosen ? "true" : undefined}
                  >
                    <button
                      type="button"
                      class={["run", { running: on }]}
                      aria-label={`${on ? "Stop" : "Start"} ${instance.name} (tree)`}
                      onclick={() => toggle(instance.name)}
                    >
                      {@render icon(on)}
                    </button>
                    <!-- @req FR-1298 -->
                    <button
                      type="button"
                      class="pick"
                      title={targetsText(show, instance)}
                      onclick={() =>
                        onSelect({ kind: "instance", name: instance.name, definition: node.name })}
                    >
                      {instance.name}
                    </button>
                    <!-- @req FR-1284 -->
                    {#if instance.muted}
                      <span class="mbadge" role="img" aria-label="muted">M</span>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
    </li>
    <li aria-label="Library">
      <div class="branch">Library</div>
      <p class="library-help">Definitions stored for every project.</p>
      <ul>
        {#each library as entry (entry)}
          <li data-library={entry}>
            <div class="library-node">
              <span class="library-name">{entry}</span>
              <!-- @req FR-1626 -->
              <button
                type="button"
                class="library-add"
                aria-label={`Add ${entry} from the library`}
                onclick={() => onCopyLibrary(entry)}
              >
                + Add
              </button>
              <span class="more">
                <button
                  type="button"
                  class="small"
                  aria-label={`More for ${entry} in the library`}
                  aria-haspopup="menu"
                  aria-expanded={libraryMenu === entry}
                  onclick={() => (libraryMenu = libraryMenu === entry ? "" : entry)}
                >
                  ⋯
                </button>
                {#if libraryMenu === entry}
                  <div class="pop" role="menu">
                    <button type="button" role="menuitem" class="danger" onclick={() => ask(entry)}>
                      Delete
                    </button>
                  </div>
                {/if}
              </span>
            </div>
            {#if discard === entry}
              <div class="fx-row" role="alert">
                <span>Delete “{entry}” from the library? Projects keep their copies.</span>
                <button type="button" class="danger" onclick={remove}>Delete from library</button>
                <button type="button" class="keep" onclick={keep}>Keep</button>
              </div>
            {/if}
          </li>
        {:else}
          {#if !text && ctx.effectLibrary}<li class="library-help">
              The library is empty. Choose “Store in library” from a project definition's menu to
              add one.
            </li>{/if}
        {/each}
      </ul>
    </li>
  </ul>
</nav>

<style>
  nav {
    flex: 0 0 260px;
    box-sizing: border-box;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 8px;
    border-right: 1px solid var(--line);
    background: var(--surface);
  }
  /* In a drawer the panel draws the edge. */
  :global(.sheet) nav {
    padding: 0;
    border: 0;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    flex-wrap: nowrap;
    overflow: auto;
  }
  .scroll > li {
    flex: none;
  }
  button {
    min-height: 0;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    padding: 0;
  }
  button:hover:not(:disabled) {
    background: var(--line);
  }
  .node,
  .instance {
    display: flex;
    align-items: center;
    gap: 4px;
    border: 1px solid transparent;
    border-radius: 6px;
  }
  .node {
    margin-top: 4px;
    font-size: 14px;
  }
  /* @req FR-1291: indented further and in smaller text than the effects. */
  .instance {
    padding-left: 36px;
    font-size: 12px;
  }
  /* @req FR-1284 */
  .instance.muted .pick {
    opacity: 0.5;
  }
  .mbadge {
    flex: none;
    margin-right: 6px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--warn);
    color: var(--warn-ink);
    font-size: 11px;
    font-weight: 800;
  }
  .on {
    background: var(--accent-bg);
    border-color: var(--accent-line);
  }
  /* Names start at the left, so the instances stand indented (FR-1291). */
  .pick {
    flex: 1;
    justify-content: flex-start;
    min-width: 0;
    min-height: 30px;
    overflow: hidden;
    padding: 2px 4px;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: inherit;
  }
  .every {
    flex: none;
    justify-content: center;
    padding: 2px 8px;
    font-size: 13px;
    font-weight: 600;
  }
  small {
    margin-left: 4px;
    color: var(--muted);
  }
  .fold,
  .small {
    flex: none;
    width: 22px;
    height: 26px;
    color: var(--muted);
  }
  .add {
    border-color: var(--line-strong);
    color: var(--text);
  }
  .run {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border-color: var(--line-strong);
  }
  .run.running {
    border-color: var(--ok-line);
    background: var(--ok-bg);
    color: var(--ok);
  }
  .more {
    flex: none;
    position: relative;
  }
  .pop {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 30;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: max-content;
    padding: 6px;
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .pop button {
    min-height: 36px;
    padding: 0 10px;
    text-align: left;
    font-size: 13px;
  }
  .branch {
    padding: 8px 4px 3px;
    font-size: 12px;
    font-weight: 700;
    color: var(--muted);
  }
  .library-help {
    margin: 2px 4px 8px;
    color: var(--muted);
    font-size: 12px;
  }
  .library-node {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px 4px;
  }
  .library-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .library-add {
    min-height: 30px;
    padding: 0 7px;
    border-color: var(--line-strong);
    white-space: nowrap;
  }
  .fx-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 6px;
    font-size: 12px;
  }
  .fx-row span {
    flex-basis: 100%;
  }
  .fx-row button {
    min-height: 34px;
    padding: 0 8px;
    border-color: var(--line-strong);
  }
  @media (pointer: coarse) {
    .library-add,
    .library-node .small,
    .fx-row button,
    .pop button {
      min-width: 44px;
      min-height: 44px;
    }
  }
</style>
