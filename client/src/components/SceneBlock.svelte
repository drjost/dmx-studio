<script lang="ts">
  // The SCENE block: the picker that recalls a scene, the status of the
  // current scene and Save and Save as new (FR-1128); the phone recalls only
  // (FR-1139).
  import { onDestroy, untrack } from "svelte";
  import type { ClientMessage } from "../protocol/ClientMessage";
  import type { State } from "../protocol/State";
  import {
    changedOutside,
    leaveSceneMessage,
    NO_SCENE,
    recallSceneMessage,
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

  function recall(event: Event) {
    const name = (event.target as HTMLSelectElement).value;
    // @req FR-1419
    send(name ? recallSceneMessage(name) : leaveSceneMessage());
  }

  function save() {
    send(saveMessage(include));
    scenesView.include = [];
  }
</script>

<!-- @req FR-1128, FR-1139 -->
<div class={["sceneblock", { compact: !editable }]} role="group" aria-label="Scene">
  <span class="cap">Scene</span>
  <select value={show.current_scene ?? ""} onchange={recall} aria-label="Recall scene">
    <option value="">{NO_SCENE}</option>
    {#each show.scenes as s (s.name)}
      <option value={s.name}>{s.name}</option>
    {/each}
  </select>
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
  .sceneblock select,
  .sceneblock button {
    width: 100%;
    min-width: 0;
    font-size: var(--fs-small);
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
