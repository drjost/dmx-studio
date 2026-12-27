<script lang="ts" module>
  import { flushSync, type Snippet } from "svelte";
  import type { Attachment } from "svelte/attachments";

  /** A button of the actions zone, of the primary zone or of the ⋯ menu. */
  export interface ViewAction {
    label: string;
    run: () => void;
    disabled?: boolean;
    title?: string;
    /** Shown beside the label in the ⋯ menu, e.g. "Ctrl+D". */
    shortcut?: string;
    /** More behaviour of the button, e.g. press and hold or a drop target. */
    attach?: Attachment<HTMLElement>;
  }

  /** A toggle of a panel at the left or the right end of the bar. */
  export interface PanelToggle {
    label: string;
    /** Whether the panel is open. */
    pressed: boolean;
    onToggle: () => void;
    disabled?: boolean;
  }

  /** The sub-views as one segmented control. */
  export interface ViewTabs {
    /** The accessible name of the control. */
    label: string;
    items: { id: string; label: string }[];
    chosen: string;
    onPick: (id: string) => void;
    /** Stands at the end of the control, e.g. "+" for a new page. */
    trailing?: Snippet;
  }

  /** The search field; the view keeps the text (`lib/viewbar.ts`). */
  export interface ViewSearch {
    /** The accessible name of the field. */
    label: string;
    placeholder: string;
    value: string;
    oninput: (value: string) => void;
    clearLabel?: string;
  }
</script>

<script lang="ts">
  // The one view bar below the top bar (ADR-0126, FR-1080 to FR-1088). Its
  // zones always stand in this order; a view leaves out what it does not have:
  //
  //   left    toggle of the left panel (`left`)
  //   name    name of a view without a tab in the top bar (`name`)
  //   tabs    sub-views (`tabs`)
  //   filters any controls (`filters` snippet)
  //   search  one field of 260 px with × and Escape (`search`)
  //   status  count or state (`status` snippet)
  //   actions outlined buttons (`actions`)
  //   primary one filled button (`primary`: a ViewAction, or a snippet that
  //           draws its own button with the classes "vb-btn vb-primary",
  //           e.g. with a menu)
  //   help    the ? popover with legends and long hints (`help` snippet)
  //   menu    the ⋯ menu with the rare actions (`menu`)
  //   right   toggles of the right panel(s) (`right`)
  //
  // If the row does not fit, the actions move into the ⋯ menu first and the
  // filters next (FR-1088). The bar holds no state of the view: panels,
  // sub-view and search text come in as props.

  let {
    label,
    left,
    name,
    tabs,
    filters,
    search,
    status,
    actions = [],
    primary,
    help,
    menu = [],
    right = [],
  }: {
    /** The view, as the accessible name of the bar. */
    label: string;
    left?: PanelToggle;
    name?: string;
    tabs?: ViewTabs;
    filters?: Snippet;
    search?: ViewSearch;
    status?: Snippet;
    actions?: ViewAction[];
    primary?: ViewAction | Snippet;
    help?: Snippet;
    menu?: ViewAction[];
    right?: PanelToggle[];
  } = $props();

  let bar: HTMLElement | undefined = $state();
  /** 0: all in the row; 1: actions in the menu; 2: filters in the menu too. */
  let level = $state(0);
  let popup: "help" | "menu" | undefined = $state();

  const listed = $derived(level > 0 ? [...actions, ...menu] : menu);
  const filtersListed = $derived(level > 1 && filters !== undefined);

  // @req FR-1088
  $effect(() => {
    const row = bar;
    if (!row) return;
    const fit = () => {
      // An open popover is part of the width; measured again when it closes.
      if (popup !== undefined) return;
      for (let next = 0; next <= 2; next++) {
        level = next;
        flushSync();
        if (row.scrollWidth <= row.clientWidth) break;
      }
    };
    const changes = new MutationObserver(() => watch());
    const size = typeof ResizeObserver === "undefined" ? undefined : new ResizeObserver(watch);
    /** Fits the row without seeing the changes that fitting itself makes. */
    function watch() {
      changes.disconnect();
      fit();
      changes.observe(row!, { childList: true, subtree: true, characterData: true });
    }
    size?.observe(row);
    queueMicrotask(watch);
    return () => {
      changes.disconnect();
      size?.disconnect();
    };
  });

  const toggle = (which: "help" | "menu") => (popup = popup === which ? undefined : which);

  // @req FR-1085, FR-1086
  function outside(event: Event) {
    if (popup === undefined) return;
    const anchor = bar?.querySelector(`[data-zone="${popup}"]`);
    if (!anchor?.contains(event.target as Node)) popup = undefined;
  }
  function escape(event: KeyboardEvent) {
    if (event.key === "Escape") popup = undefined;
  }

  function choose(action: ViewAction) {
    popup = undefined;
    action.run();
  }
</script>

<svelte:window onpointerdown={outside} onkeydown={escape} />

{#snippet panel(side: "left" | "right", t: PanelToggle)}
  <!-- @req FR-1087 -->
  <button
    type="button"
    class={["vb-btn", "vb-toggle", { on: t.pressed }]}
    aria-pressed={t.pressed}
    disabled={t.disabled}
    onclick={t.onToggle}
  >
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      aria-hidden="true"
    >
      <rect x="3" y="4" width="18" height="16" rx="2"></rect>
      <path d={side === "left" ? "M9 4v16" : "M15 4v16"}></path>
    </svg>
    {t.label}
  </button>
{/snippet}

{#snippet button(a: ViewAction, primaryButton: boolean)}
  <button
    type="button"
    class={["vb-btn", { "vb-primary": primaryButton }]}
    disabled={a.disabled}
    title={a.title}
    onclick={a.run}
    {@attach a.attach}
  >
    {a.label}
  </button>
{/snippet}

<!-- @req FR-1080, FR-1081, FR-1084 -->
<div
  class={["viewbar", { tight: level > 1 }]}
  role="toolbar"
  aria-label={`${label} view bar`}
  bind:this={bar}
>
  {#if left}
    <div class="vb-zone" data-zone="left">{@render panel("left", left)}</div>
  {/if}
  {#if name}
    <div class="vb-zone" data-zone="name"><h1>{name}</h1></div>
  {/if}
  {#if tabs}
    <!-- @req FR-1082 -->
    <div class="vb-zone vb-tabs" data-zone="tabs">
      <div class="vb-seg" role="tablist" aria-label={tabs.label}>
        {#each tabs.items as item (item.id)}
          <button
            type="button"
            role="tab"
            aria-selected={tabs.chosen === item.id}
            onclick={() => tabs.onPick(item.id)}
          >
            {item.label}
          </button>
        {/each}
        {@render tabs.trailing?.()}
      </div>
    </div>
  {/if}
  {#if filters && !filtersListed}
    <div class="vb-zone" data-zone="filters">{@render filters()}</div>
  {/if}
  {#if search}
    <!-- @req FR-1083 -->
    <div class="vb-zone vb-search" data-zone="search">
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
        aria-label={search.label}
        placeholder={search.placeholder}
        value={search.value}
        oninput={(e) => search.oninput(e.currentTarget.value)}
        onkeydown={(e) => {
          if (e.key !== "Escape") return;
          e.stopPropagation();
          e.currentTarget.value = "";
          search.oninput("");
        }}
      />
      {#if search.value}
        <button
          type="button"
          class="vb-clear"
          aria-label={search.clearLabel ?? "Clear search"}
          onclick={() => search.oninput("")}
        >
          ×
        </button>
      {/if}
    </div>
  {/if}
  {#if status}
    <div class="vb-zone vb-status" data-zone="status">{@render status()}</div>
  {/if}
  <div class="vb-gap"></div>
  {#if level === 0 && actions.length > 0}
    <div class="vb-zone" data-zone="actions">
      {#each actions as a (a.label)}
        {@render button(a, false)}
      {/each}
    </div>
  {/if}
  {#if primary}
    <div class="vb-zone" data-zone="primary">
      {#if typeof primary === "function"}
        {@render primary()}
      {:else}
        {@render button(primary, true)}
      {/if}
    </div>
  {/if}
  {#if help}
    <!-- @req FR-1086 -->
    <div class="vb-zone vb-anchor" data-zone="help">
      <button
        type="button"
        class="vb-btn vb-icon"
        aria-label="Help"
        aria-expanded={popup === "help"}
        onclick={() => toggle("help")}
      >
        ?
      </button>
      {#if popup === "help"}
        <div class="vb-pop" role="note">{@render help()}</div>
      {/if}
    </div>
  {/if}
  {#if listed.length > 0 || filtersListed}
    <!-- @req FR-1085 -->
    <div class="vb-zone vb-anchor" data-zone="menu">
      <button
        type="button"
        class="vb-btn vb-icon"
        aria-label="More actions"
        aria-haspopup="menu"
        aria-expanded={popup === "menu"}
        onclick={() => toggle("menu")}
      >
        ⋯
      </button>
      {#if popup === "menu"}
        <div class="vb-pop" role="menu">
          {#if filtersListed}
            <div class="vb-popfilters">{@render filters?.()}</div>
          {/if}
          {#each listed as a (a.label)}
            <button
              type="button"
              role="menuitem"
              class="vb-item"
              disabled={a.disabled}
              title={a.title}
              onclick={() => choose(a)}
              {@attach a.attach}
            >
              <span>{a.label}</span>
              {#if a.shortcut}{" "}<kbd>{a.shortcut}</kbd>{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
  {#if right.length > 0}
    <div class="vb-zone" data-zone="right">
      {#each right as t (t.label)}
        {@render panel("right", t)}
      {/each}
    </div>
  {/if}
</div>

<style>
  .viewbar {
    flex: none;
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 10px;
    min-height: 56px;
    box-sizing: border-box;
    padding: 0 16px;
    border-bottom: 1px solid var(--line);
    background: var(--bg);
    font-size: 13px;
    white-space: nowrap;
  }
  .vb-zone {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .vb-gap {
    flex: 1;
  }
  /* Nothing gives way before the actions and the filters have moved (FR-1088). */
  .tight .vb-tabs,
  .tight .vb-status {
    flex: 0 1 auto;
    min-width: 0;
  }
  h1 {
    margin: 0;
    font-size: 16px;
  }
  /* Also buttons that the view draws into the bar. */
  .viewbar :global(.vb-btn) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 40px;
    padding: 0 14px;
    box-sizing: border-box;
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
  }
  .viewbar :global(.vb-btn.vb-primary) {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--accent-ink);
  }
  .vb-toggle.on {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .vb-icon {
    min-width: 40px;
  }
  /* @req FR-1082 */
  .vb-seg {
    display: flex;
    gap: 2px;
    min-width: 0;
    overflow-x: auto;
    padding: 3px;
    border-radius: var(--radius);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .vb-seg :global(button) {
    flex: none;
    min-height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
    font-size: 13px;
    font-weight: 600;
  }
  .vb-seg :global(button[aria-selected="true"]) {
    background: #2a3340;
    color: var(--text);
  }
  /* @req FR-1083 */
  .vb-search {
    width: 260px;
    height: 40px;
    padding: 0 10px;
    box-sizing: border-box;
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
    color: var(--muted);
  }
  .vb-search input {
    flex: 1;
    min-width: 0;
    min-height: 0;
    padding: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--text);
    font-size: 13px;
  }
  .vb-search:focus-within {
    border-color: var(--accent);
  }
  .vb-clear {
    min-height: 0;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 16px;
  }
  .vb-status {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--muted);
  }
  .vb-anchor {
    position: relative;
  }
  .vb-pop {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: 30;
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: max-content;
    min-width: 12rem;
    max-width: min(360px, 90vw);
    padding: 8px;
    background: var(--surface-2);
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
    white-space: normal;
    line-height: 1.45;
  }
  .vb-popfilters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .vb-item {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    min-height: 40px;
    border: 0;
    background: transparent;
    text-align: left;
  }
  kbd {
    color: var(--muted);
    font-family: var(--mono);
    font-size: 11px;
  }
  @media (pointer: coarse) {
    .viewbar :global(.vb-btn),
    .vb-item {
      min-height: var(--live-h);
    }
  }
</style>
