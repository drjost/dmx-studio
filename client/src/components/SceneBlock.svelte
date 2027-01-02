<script lang="ts">
  // The SCENE block: the picker that recalls a scene, the status of the
  // current scene and Save and Save as new (FR-1128); the phone recalls only
  // (FR-1139). The picker is a button with a list of its own, because a select
  // cannot report that the current scene is chosen again (FR-1637).
  import { flushSync, onDestroy, untrack } from "svelte";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { State } from "../protocol/State";
  import {
    changedOutside,
    leaveSceneMessage,
    NO_SCENE,
    recallSceneMessage,
    resetSceneMessage,
    samePart,
    saveAsNewMessage,
    saveMessage,
    statusText,
  } from "../lib/scenes";
  import { scenesView } from "../lib/scenesview.svelte";

  let {
    show,
    send,
    editable,
  }: { show: State; send: (message: ClientMessage) => void; editable: boolean } = $props();

  let now = $state(Date.now());
  // The time the recall ends on this device.
  let ends = $state(0);
  // Derived, so that a new state with the same values does not count anew.
  const left = $derived(show.scene_fading_ms);
  const scene = $derived(show.current_scene);
  // @req FR-1128, FR-1139
  $effect(() => {
    const ms = left;
    void scene;
    untrack(() => {
      now = Date.now();
      ends = ms ? now + ms : 0;
    });
  });
  const timer = setInterval(() => (now = Date.now()), 200);
  onDestroy(() => clearInterval(timer));

  const fading = $derived(Math.max(0, ends - now));
  const status = $derived(statusText(show, fading));
  const include = $derived(
    scenesView.include.filter((p) => changedOutside(show).some((c) => samePart(c, p))),
  );

  // The picker (FR-1637); the empty name stands for "No scene".
  const names = $derived(["", ...show.scenes.map((s) => s.name)]);
  const current = $derived(show.current_scene ?? "");
  let open = $state(false);
  let root: HTMLElement | undefined = $state();
  let button: HTMLButtonElement | undefined = $state();
  let list: HTMLElement | undefined = $state();

  const entries = () => [...(list?.querySelectorAll<HTMLElement>('[role="option"]') ?? [])];

  const messageBar = () => document.querySelector<HTMLElement>(".messages");

  /**
   * Puts the list beside the button, fixed to the window, so that no bar or
   * strip cuts it off: below, or above where there is more room, as on the
   * bottom bar of the phone; moved left where the window ends. It stays clear
   * of the message bar, which is at the end of the window or, on the upright
   * phone, above the masters bar.
   */
  function position() {
    if (!list || !button) return;
    const anchor = button.getBoundingClientRect();
    const edge = 8;
    list.style.minWidth = `${anchor.width}px`;
    // @req FR-1613
    const bar = messageBar()?.getBoundingClientRect();
    const message = bar?.height ? bar : undefined;
    const over = message !== undefined && message.bottom <= anchor.top;
    const floor = message && !over ? message.top : window.innerHeight;
    const ceiling = Math.min(anchor.top, message?.top ?? anchor.top);
    const below = floor - anchor.bottom - edge - 4;
    const above = ceiling - edge - 4;
    const up = list.scrollHeight + 2 > below && above > below;
    list.style.top = up ? "auto" : `${anchor.bottom + 4}px`;
    list.style.bottom = up ? `${window.innerHeight - ceiling + 4}px` : "auto";
    list.style.maxHeight = `${Math.max(0, up ? above : below)}px`;
    const room = window.innerWidth - list.offsetWidth - edge;
    list.style.left = `${Math.max(edge, Math.min(anchor.left, room))}px`;
  }

  /** Follows the button; a scroll of the list itself does not move it. */
  function moved(event: Event) {
    if (event.target !== list) position();
  }

  // The open list follows the message bar as it grows and shrinks.
  $effect(() => {
    const bar = open ? messageBar() : null;
    if (!bar || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => position());
    observer.observe(bar);
    return () => observer.disconnect();
  });

  function focusMarked() {
    const marked = entries()[Math.max(0, names.indexOf(current))];
    marked?.focus();
    // The focus alone leaves an entry that is half in view where it is.
    marked?.scrollIntoView?.({ block: "nearest" });
  }

  function openList() {
    open = true;
    flushSync();
    position();
    focusMarked();
  }

  // An entry that has the focus can be deleted or renamed on another device.
  let focused: HTMLElement | undefined;
  $effect.pre(() => {
    void names;
    focused = entries().find((e) => e === document.activeElement);
  });
  $effect(() => {
    void names;
    untrack(() => {
      if (!focused || !open || document.activeElement === focused) return;
      if (focused.isConnected) focused.focus();
      else focusMarked();
    });
  });

  /** A key that chooses and is held down; it must not act again. */
  const held = (event: KeyboardEvent) =>
    event.repeat && (event.key === "Enter" || event.key === " ");

  function close() {
    open = false;
    button?.focus();
  }

  function choose(name: string) {
    close();
    // @req FR-1419, FR-1637
    if (!name) send(leaveSceneMessage());
    else send(name === show.current_scene ? resetSceneMessage(name) : recallSceneMessage(name));
  }

  function keys(event: KeyboardEvent) {
    if (held(event)) {
      event.preventDefault();
      return;
    }
    const all = entries();
    const at = all.indexOf(document.activeElement as HTMLElement);
    const to = {
      ArrowDown: Math.min(all.length - 1, at + 1),
      ArrowUp: Math.max(0, at - 1),
      Home: 0,
      End: all.length - 1,
    }[event.key];
    if (to !== undefined) all[to]?.focus();
    else if (event.key === "Enter" || event.key === " ") {
      const name = names[at];
      if (name !== undefined) choose(name);
    } else if (event.key === "Escape") close();
    else {
      // Tab goes on from the button.
      if (event.key === "Tab") close();
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  function outside(event: Event) {
    if (open && !root?.contains(event.target as Node)) open = false;
  }

  function save() {
    send(saveMessage(include));
    scenesView.include = [];
  }
</script>

<svelte:window onpointerdown={outside} onresize={position} onscrollcapture={moved} />

<!-- @req FR-1128, FR-1139 -->
<div class={["sceneblock", { compact: !editable }]} role="group" aria-label="Scene">
  <span class="cap">Scene</span>
  <!-- @req FR-1637 -->
  <div class="picker" bind:this={root}>
    <button
      type="button"
      class="choice"
      bind:this={button}
      aria-label={`Recall scene, now ${current || NO_SCENE}`}
      aria-haspopup="listbox"
      aria-expanded={open}
      onclick={() => (open ? close() : openList())}
      onkeydown={(event) => held(event) && event.preventDefault()}
    >
      <span class="name">{current || NO_SCENE}</span>
      <svg width="10" height="6" viewBox="0 0 10 6" aria-hidden="true">
        <path d="M1 1l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.5"></path>
      </svg>
    </button>
    {#if open}
      <div
        class="list"
        role="listbox"
        aria-label="Scenes"
        tabindex="-1"
        bind:this={list}
        onkeydown={keys}
      >
        {#each names as name (name)}
          <button
            type="button"
            role="option"
            tabindex="-1"
            aria-selected={name === current}
            onclick={() => choose(name)}
          >
            {name || NO_SCENE}
          </button>
        {/each}
      </div>
    {/if}
  </div>
  <span class={["status", { modified: show.scene_modified && fading === 0 }]} role="status">
    {status}
  </span>
  {#if editable}
    <button
      type="button"
      onclick={save}
      disabled={!show.current_scene || (!show.scene_modified && include.length === 0)}
    >
      Save
    </button>
    <button type="button" onclick={() => send(saveAsNewMessage())}>Save as new</button>
  {/if}
</div>

<style>
  .sceneblock {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    width: 100%;
  }
  .picker,
  .sceneblock button {
    width: 100%;
    min-width: 0;
    font-size: var(--fs-small);
  }
  /* The size and look of a select (app.css). */
  .sceneblock .choice {
    justify-content: space-between;
    height: var(--control-h);
    min-height: 0;
    padding: 0 12px;
    background: var(--bg);
    font-weight: 400;
  }
  .choice .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .choice svg {
    flex: none;
    color: var(--muted);
  }
  .list {
    position: fixed;
    z-index: 40;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: max-content;
    max-width: min(320px, calc(100vw - 16px));
    padding: 6px;
    overflow-y: auto;
    overscroll-behavior: contain;
    background: var(--surface-2);
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
  }
  .sceneblock .list button {
    flex: none;
    justify-content: flex-start;
    height: auto;
    min-height: 36px;
    padding: 4px 10px;
    border-color: transparent;
    background: transparent;
    text-align: left;
    white-space: normal;
    overflow-wrap: anywhere;
    font-size: 13px;
  }
  .sceneblock .list button[aria-selected="true"] {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .sceneblock .list button:focus-visible {
    outline-offset: -2px;
  }
  @media (pointer: coarse) {
    .sceneblock .choice {
      height: var(--touch);
      border: 4px solid transparent;
      background-clip: padding-box;
      box-shadow: inset 0 0 0 1px var(--control-line);
      padding: 0 10px;
    }
    .sceneblock .list button {
      min-height: var(--touch);
    }
  }
  .compact {
    width: 7rem;
    gap: 2px;
  }
  .compact .cap {
    display: none;
  }
  .status {
    font-size: var(--fs-label);
    color: var(--muted);
    text-align: center;
    white-space: nowrap;
  }
  .status.modified {
    color: var(--accent);
    font-weight: 700;
    animation: blink 1s steps(2, start) infinite;
  }
  @keyframes blink {
    to {
      visibility: hidden;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .status.modified {
      animation: none;
    }
  }
</style>
