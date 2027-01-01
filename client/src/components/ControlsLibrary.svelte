<script lang="ts">
  // @req FR-1620, FR-906: the branches of the Controls panel in Live.
  import type { State } from "../protocol/State";
  import { created, drawerItems, DRAWER_TABS, type DrawerItem, type DrawerTab } from "../lib/pages";
  import { displayItems } from "../lib/displays";
  import { chipLook } from "../lib/livecard";
  import Panel from "../screens/Panel.svelte";

  type Picked = { name: string; item: DrawerItem };
  type Branch = DrawerTab | "Displays";
  let {
    show,
    docked,
    open,
    armed,
    onclose,
    onarm,
    ongrab,
  }: {
    show: State;
    docked: boolean;
    open: boolean;
    armed: Picked | undefined;
    onclose: () => void;
    onarm: (pick: Picked) => void;
    ongrab: (event: PointerEvent, pick: Picked) => void;
  } = $props();

  const branches: Branch[] = ["Controls", "Displays", ...DRAWER_TABS.slice(1)];
  let expanded = $state<Branch[]>(["Controls", "Displays"]);
  let search = $state("");
  const query = $derived(search.trim().toLowerCase());
  const matches = $derived.by(() =>
    branches.flatMap((branch) => {
      const items: (Picked & { description?: string })[] =
        branch === "Displays" ? displayItems() : drawerItems(show, branch);
      const found = query ? items.filter(({ name }) => name.toLowerCase().includes(query)) : items;
      return query && !found.length ? [] : [{ branch, found }];
    }),
  );
</script>

{#snippet library()}
  <div class="head">
    {#if docked}<h2>Controls</h2>{/if}
    <span>Drag an item or tap it, then tap a cell.</span>
    <input
      type="search"
      aria-label="Search controls"
      placeholder="Search controls"
      bind:value={search}
    />
  </div>
  <ul class="tree">
    {#each matches as { branch, found } (branch)}
      {const visible = $derived(!!query || expanded.includes(branch))}
      <li>
        <button
          type="button"
          class="branch"
          aria-expanded={visible}
          disabled={!!query}
          onclick={() =>
            (expanded = visible ? expanded.filter((b) => b !== branch) : [...expanded, branch])}
        >
          <span aria-hidden="true">{visible ? "▾" : "▸"}</span>
          {branch}
          <small>{found.length}</small>
        </button>
        {#if visible}
          {#each found as pick (pick.name)}
            {const size = $derived(created(pick.item))}
            {const look = $derived(chipLook(branch === "Displays" ? "Controls" : branch, size))}
            <button
              type="button"
              class="item"
              aria-pressed={armed?.item.type === pick.item.type && armed.name === pick.name}
              title={pick.description ?? `${pick.name} ${look.hint}`}
              onpointerdown={(event) => ongrab(event, pick)}
              onclick={(event) => {
                if (!event.detail) onarm(pick);
              }}
            >
              <span class="mark" style:background={look.colour}></span>
              <span class="name">{pick.name}</span>
              <small>{size.w}×{size.h}</small>
              {#if pick.description}
                <span class="description">{pick.description}</span>
              {/if}
            </button>
          {:else}
            <p class="none">No {branch.toLowerCase()} in this project yet.</p>
          {/each}
        {/if}
      </li>
    {:else}
      <li class="none">Nothing found.</li>
    {/each}
  </ul>
{/snippet}

{#if open}
  {#if docked}
    <aside aria-label="Controls">
      {@render library()}
    </aside>
  {:else}
    <Panel title="Controls" mode="drawer" edge="left" full {onclose}>
      {@render library()}
    </Panel>
  {/if}
{/if}

<style>
  aside {
    box-sizing: border-box;
    flex: 0 0 260px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--line);
    background: var(--surface);
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 14px;
    font-size: var(--fs-small);
    color: var(--muted);
  }
  h2 {
    margin: 0;
    color: var(--text);
  }
  input {
    min-height: 40px;
    margin-top: 6px;
  }
  .tree {
    margin: 0;
    padding: 0 8px 8px;
    overflow: auto;
    list-style: none;
  }
  button {
    justify-content: flex-start;
    gap: 10px;
    width: 100%;
    min-height: 36px;
    height: auto;
    padding: 6px 12px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    font-size: 13px;
    text-align: left;
  }
  button:enabled:hover {
    background: var(--surface-3);
  }
  .branch:disabled {
    opacity: 1;
    cursor: default;
  }
  .item {
    display: grid;
    grid-template-columns: 10px minmax(0, 1fr) auto;
    row-gap: 2px;
    padding-left: 34px;
    font-weight: 500;
    white-space: normal;
    touch-action: pan-y;
    user-select: none;
    -webkit-user-select: none;
    cursor: grab;
  }
  .item[aria-pressed="true"] {
    background: var(--accent-bg);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .name {
    overflow-wrap: anywhere;
  }
  .mark {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  small,
  .description,
  .none {
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 500;
  }
  small {
    margin-left: auto;
  }
  .description {
    grid-column: 2 / -1;
    min-width: 0;
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
    line-height: 1.4;
  }
  .none {
    padding: 8px 14px;
  }
  @media (pointer: coarse) {
    button {
      min-height: var(--touch);
    }
  }
</style>
