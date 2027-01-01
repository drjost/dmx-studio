<script lang="ts" module>
  import { flushSync, type Snippet } from "svelte";
  import type { Attachment } from "svelte/attachments";

  /** A button of the actions zone, of the primary zone or of the ⋯ menu. */
  export interface ViewAction {
    label: string;
    run: () => void;
    disabled?: boolean;
    title?: string;
    /** The accessible name where it says more than the label. */
    ariaLabel?: string;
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
    /** Only keeps the place of the toggle of another sub-view, unseen. */
    reserved?: boolean;
  }

  /** The sub-views as one segmented control. */
  export interface ViewTabs {
    /** The accessible name of the control. */
    label: string;
    items: { id: string; label: string; title?: string }[];
    chosen: string;
    onPick: (id: string) => void;
    /** Stands at the end of the control, e.g. "+" for a new page. */
    trailing?: Snippet;
    /** Buttons before and after the control that step through the sub-views. */
    step?: { what: string; previous: () => void; next: () => void };
  }

  /**
   * An attachment of an action that is done while still pressed (press and
   * hold) sends this event from its button to close the ⋯ menu.
   */
  export const CLOSE_MENU = "vbclose";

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
  // filters next (FR-1088). On the phone only the sub-views, a search button
  // and the ⋯ menu with all the rest are shown (FR-1089). The bar holds no state of the view: panels,
  // sub-view and search text come in as props.

  let {
    label,
    left,
    afterLeft,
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
    phone = false,
  }: {
    /** The view, as the accessible name of the bar. */
    label: string;
    left?: PanelToggle;
    /** An action immediately after the left panel toggle. */
    afterLeft?: Snippet;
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
    /** The phone layout (FR-1089). */
    phone?: boolean;
  } = $props();

  /** On the phone: whether the search field is open across the row. */
  let finding = $state(false);

  let bar: HTMLElement | undefined = $state();
  /** 0: all in the row; 1: actions in the menu; 2: filters in the menu too. */
  let level = $state(0);
  let popup: "help" | "menu" | undefined = $state();

  /** A primary that is a plain action stands first in the menu of the phone. */
  const first = $derived(phone && primary && typeof primary !== "function" ? [primary] : []);
  const listed = $derived(phone || level > 0 ? [...actions, ...menu] : menu);
  const filtersListed = $derived((phone || level > 1) && filters !== undefined);
  /** The panel toggles that the menu of the phone holds. */
  const panels = $derived(
    phone ? [...(left ? [left] : []), ...right].filter((t) => !t.reserved) : [],
  );

  // @req FR-1088
  $effect(() => {
    const row = bar;
    if (!row || phone) return;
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

  /** Closes the menu when an action says it is done while still pressed. */
  const closable: Attachment<HTMLElement> = (node) => {
    const close = () => (popup = undefined);
    node.addEventListener(CLOSE_MENU, close);
    return () => node.removeEventListener(CLOSE_MENU, close);
  };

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
    class={["vb-btn", "vb-toggle", { on: t.pressed, "vb-reserved": t.reserved }]}
    aria-pressed={t.pressed}
    aria-hidden={t.reserved ? "true" : undefined}
    disabled={t.disabled || t.reserved}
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
    aria-label={a.ariaLabel}
    onclick={a.run}
    {@attach a.attach}
  >
    {a.label}
  </button>
{/snippet}

{#snippet magnifier()}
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
{/snippet}

{#snippet field(search: ViewSearch)}
  <!-- @req FR-1083 -->
  <div class={["vb-zone", "vb-search", { wide: phone }]} data-zone="search">
    {@render magnifier()}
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
        finding = false;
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
{/snippet}

{#snippet subviews()}
  {#if tabs}
    <!-- @req FR-1082 -->
    <div class="vb-zone vb-tabs" data-zone="tabs">
      {#if tabs.step}
        <!-- @req FR-1269 -->
        <button
          type="button"
          class="vb-btn vb-icon"
          aria-label={`Previous ${tabs.step.what}`}
          title={`Previous ${tabs.step.what}`}
          onclick={tabs.step.previous}
        >
          ‹
        </button>
      {/if}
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
      {#if tabs.step}
        <button
          type="button"
          class="vb-btn vb-icon"
          aria-label={`Next ${tabs.step.what}`}
          title={`Next ${tabs.step.what}`}
          onclick={tabs.step.next}
        >
          ›
        </button>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet menuItem(a: ViewAction)}
  <button
    type="button"
    role="menuitem"
    class="vb-item"
    disabled={a.disabled}
    title={a.title}
    aria-label={a.ariaLabel}
    onclick={() => choose(a)}
    {@attach a.attach}
  >
    <span>{a.label}</span>
    {#if a.shortcut}{" "}<kbd>{a.shortcut}</kbd>{/if}
  </button>
{/snippet}

{#snippet more()}
  {#if listed.length > 0 || filtersListed || panels.length > 0 || (phone && (help || primary))}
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
        <div class="vb-pop vb-menu" role="menu" {@attach closable}>
          <!-- On the phone the primary stands first, then the filters (FR-1089). -->
          {#each first as a (a.label)}
            {@render menuItem(a)}
          {/each}
          {#if phone && typeof primary === "function"}
            {@render primary()}
          {/if}
          {#if filtersListed}
            <div class="vb-popfilters">{@render filters?.()}</div>
          {/if}
          {#each listed as a (a.label)}
            {@render menuItem(a)}
          {/each}
          {#each panels as t (t.label)}
            <button
              type="button"
              role="menuitemcheckbox"
              class={["vb-item", "vb-toggle", { on: t.pressed }]}
              aria-checked={t.pressed}
              disabled={t.disabled}
              onclick={() => {
                popup = undefined;
                t.onToggle();
              }}
            >
              <span>{t.label}</span>
            </button>
          {/each}
          {#if phone && help}
            <div class="vb-pophelp">{@render help()}</div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
{/snippet}

<!-- @req FR-1080, FR-1081, FR-1084 -->
<div
  class={["viewbar", { tight: phone || level > 1 }]}
  role="toolbar"
  aria-label={`${label} view bar`}
  bind:this={bar}
>
  {#if phone}
    <!-- @req FR-1089 -->
    {#if search && finding}
      {@render field(search)}
      {#if status}
        <div class="vb-zone vb-status" data-zone="status">{@render status()}</div>
      {/if}
      <div class="vb-gap"></div>
      <div class="vb-zone" data-zone="close">
        <button
          type="button"
          class="vb-btn vb-icon"
          aria-label="Close search"
          onclick={() => (finding = false)}
        >
          Close
        </button>
      </div>
    {:else}
      {@render subviews()}
      <div class="vb-gap"></div>
      {#if search}
        <div class="vb-zone" data-zone="find">
          <button
            type="button"
            class={["vb-btn", "vb-icon", "vb-toggle", { on: search.value !== "" }]}
            aria-label="Search"
            onclick={() => {
              popup = undefined;
              finding = true;
            }}
          >
            {@render magnifier()}
          </button>
        </div>
      {/if}
      {@render more()}
    {/if}
  {:else}
    {#if left}
      <div class="vb-zone" data-zone="left">{@render panel("left", left)}</div>
    {/if}
    {#if afterLeft}
      <div class="vb-zone" data-zone="after-left">{@render afterLeft()}</div>
    {/if}
    {#if name}
      <div class="vb-zone" data-zone="name"><h1>{name}</h1></div>
    {/if}
    {@render subviews()}
    {#if filters && !filtersListed}
      <div class="vb-zone" data-zone="filters">{@render filters()}</div>
    {/if}
    {#if search}
      {@render field(search)}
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
    {@render more()}
    {#if right.length > 0}
      <div class="vb-zone" data-zone="right">
        {#each right as t (t.label)}
          {@render panel("right", t)}
        {/each}
      </div>
    {/if}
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
  .tight .vb-status > :global(*) {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The search field gives way first, down to a width that still shows a word. */
  .tight .vb-search:not(.wide) {
    flex-shrink: 1000;
    min-width: 150px;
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
  .vb-toggle.on,
  .vb-item.vb-toggle.on {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  /* Keeps the sub-views in place across sub-views (FR-1081). */
  .vb-reserved {
    visibility: hidden;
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
    background: var(--surface-seg);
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
  .vb-search.wide {
    flex: 1;
    width: auto;
  }
  .vb-menu {
    max-height: 70vh;
    overflow-y: auto;
  }
  .vb-pophelp {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 8px 0;
    border-top: 1px solid var(--line);
    color: var(--muted);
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
    /* @req NFR-020: the frame scrolls, so it cuts off the touch area of app.css. */
    .vb-seg {
      padding: 1px;
    }
    .vb-seg :global(button) {
      min-height: var(--touch);
    }
  }
</style>
