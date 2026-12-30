<script lang="ts">
  import Confirm from "./components/Confirm.svelte";
  // The Scenes panel: every scene with Recall, the contents of the selected one
  // and what a show does when control fails (FR-1133, FR-1134, FR-1136).
  import { onDestroy } from "svelte";
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { Scene } from "./protocol/Scene";
  import type { ScenePart } from "./protocol/ScenePart";
  import type { State } from "./protocol/State";
  import {
    cannotAdd,
    changedOutside,
    DEFAULT_SCENE,
    deleteSceneMessage,
    fadeMessage,
    holds,
    keepOnlyMessage,
    leaveSceneMessage,
    NO_SCENE,
    partCount,
    partKey,
    partKind,
    partMessage,
    partName,
    recallSceneMessage,
    renameSceneMessage,
    samePart,
    showParts,
    storedText,
  } from "./lib/scenes";
  import { scenesView } from "./lib/scenesview.svelte";
  import {
    deleteQuestion,
    fallbackChoice,
    setFallbackMessage,
    setHangOutputMessage,
  } from "./lib/fallback";
  import type { HangOutput } from "./protocol/HangOutput";
  import SceneTiming from "./SceneTiming.svelte";

  let {
    show,
    selection,
    send,
    editable = true,
  }: {
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    editable?: boolean;
  } = $props();

  // The scene whose timing is open.
  let timing = $state("");

  const choice = $derived(fallbackChoice(show.scenes));
  // Default first, the others as saved.
  const listed = $derived(
    [...show.scenes].sort(
      (a, b) => Number(b.name === DEFAULT_SCENE) - Number(a.name === DEFAULT_SCENE),
    ),
  );
  const selected = $derived(show.scenes.find((s) => s.name === scenesView.selected));
  const parts = $derived(showParts(show));
  const controlsAndMore = $derived(parts.filter((p) => p.type !== "Look"));
  const looks = $derived(parts.filter((p) => p.type === "Look"));
  const changed = $derived(changedOutside(show));
  const ticked = (part: ScenePart) => scenesView.include.some((p) => samePart(p, part));

  // The controls of the Live page stop marking when the panel closes.
  onDestroy(() => (scenesView.selected = null));

  // @req FR-1130
  function include(part: ScenePart) {
    scenesView.include = ticked(part)
      ? scenesView.include.filter((p) => !samePart(p, part))
      : [...scenesView.include, part];
  }

  // @req US-029, FR-069
  function chooseFallback(event: Event) {
    const value = (event.target as HTMLSelectElement).value;
    send(setFallbackMessage(value === "" ? null : value));
  }

  // @req US-030, FR-083
  function chooseHangOutput(event: Event) {
    send(setHangOutputMessage((event.target as HTMLSelectElement).value as HangOutput));
  }

  /** The question asked in the page. */
  let ask = $state<{
    question: string;
    action: string;
    danger?: boolean;
    value?: string;
    yes: (typed: string) => void;
  }>();

  // @req FR-015
  function rename(from: string) {
    ask = {
      question: `New name for the scene “${from}”`,
      action: "Rename",
      value: from,
      yes: (to) => {
        if (to.trim() === "" || to.trim() === from) return;
        if (scenesView.selected === from) scenesView.selected = to.trim();
        send(renameSceneMessage(from, to));
      },
    };
  }

  // @req FR-015, FR-084, FR-1485
  function remove(scene: string) {
    ask = {
      question: deleteQuestion(scene, show.fallback),
      action: "Delete",
      danger: true,
      yes: () => send(deleteSceneMessage(scene)),
    };
  }

  // @req FR-1134
  function setFade(scene: Scene, event: Event) {
    send(fadeMessage(scene.name, Number((event.target as HTMLInputElement).value)));
  }

  // @req FR-1147
  function keepOnly(scene: Scene) {
    ask = {
      question: `Keep only the selected fixtures in “${scene.name}”?`,
      action: "Keep only these",
      yes: () => send(keepOnlyMessage(scene.name, selection)),
    };
  }
</script>

<section>
  <!-- @req FR-1133 -->
  <ul class="list scenes">
    <!-- @req FR-1419, FR-1420 -->
    <li>
      <span class="noscene">
        <span class="grow">
          {NO_SCENE}
          {#if show.current_scene === undefined}<span class="mark">current</span>{/if}
        </span>
      </span>
      <button aria-label={`Recall ${NO_SCENE}`} onclick={() => send(leaveSceneMessage())}>
        Recall
      </button>
    </li>
    {#each listed as scene (scene.name)}
      <li class={{ selected: scene.name === scenesView.selected }}>
        <button
          class="pick"
          aria-pressed={scene.name === scenesView.selected}
          onclick={() =>
            (scenesView.selected = scenesView.selected === scene.name ? null : scene.name)}
        >
          <span class="grow">
            {scene.name}
            {#if scene.name === show.current_scene}<span class="mark">current</span>{/if}
          </span>
          <span class="meta">{partCount(scene)} parts · {scene.fade_ms / 1000} s</span>
        </button>
        <!-- @req US-007, FR-013 -->
        <button
          aria-label={`Recall ${scene.name}`}
          onclick={() => send(recallSceneMessage(scene.name))}
        >
          Recall
        </button>
      </li>
    {/each}
  </ul>

  {#if editable && changed.length > 0}
    <!-- @req FR-1130 -->
    <div class="chips" role="group" aria-label="Changed, not in the scene">
      <span>Changed, not in {show.current_scene}. Include on Save?</span>
      {#each changed as part (partKey(part))}
        <button
          type="button"
          class="chip"
          aria-pressed={ticked(part)}
          onclick={() => include(part)}
        >
          {partName(show, part)}
        </button>
      {/each}
    </div>
  {/if}

  {#if selected}
    <!-- @req FR-1134 -->
    <div class="contents" role="group" aria-label={`Contents of ${selected.name}`}>
      <h3>{selected.name}</h3>
      {#snippet row(part: ScenePart)}
        {const refused = $derived(cannotAdd(show, selected, part))}
        <li>
          <label class="check">
            <input
              type="checkbox"
              checked={holds(selected, part)}
              disabled={!editable || selected.name === DEFAULT_SCENE || refused !== ""}
              onchange={(e) =>
                send(partMessage(selected.name, part, (e.target as HTMLInputElement).checked))}
            />
            <span class="grow">{partName(show, part)}</span>
          </label>
          <span class="meta">{partKind(part)}</span>
          <span class="meta">{refused || storedText(selected, part)}</span>
        </li>
      {/snippet}
      <ul class="list parts">
        {#each controlsAndMore as part (partKey(part))}
          {@render row(part)}
        {/each}
      </ul>
      {#if looks.length > 0}
        <details>
          <summary>
            Look ({looks.filter((p) => holds(selected, p)).length} of {looks.length})
          </summary>
          <ul class="list parts">
            {#each looks as part (partKey(part))}
              {@render row(part)}
            {/each}
          </ul>
        </details>
      {/if}
      {#if editable}
        <label class="number">
          Fade (s)
          <input
            type="number"
            min="0"
            max="600"
            step="0.1"
            value={selected.fade_ms / 1000}
            onchange={(e) => setFade(selected, e)}
          />
        </label>
        <!-- @req FR-110, FR-111, FR-112, FR-1136 -->
        <div class="toolbar">
          <button
            aria-expanded={timing === selected.name}
            onclick={() => (timing = timing === selected.name ? "" : selected.name)}
          >
            Timing
          </button>
          {#if selected.name !== DEFAULT_SCENE}
            <button onclick={() => rename(selected.name)}>Rename</button>
            <button class="danger" onclick={() => remove(selected.name)}>Delete</button>
            {#if selection.length > 0}
              <button onclick={() => keepOnly(selected)}>Keep only the selected fixtures</button>
            {/if}
          {/if}
        </div>
        {#if timing === selected.name}
          <SceneTiming scene={selected} {send} close={() => (timing = "")} />
        {/if}
      {/if}
    </div>
  {:else}
    <p class="hint">Select a scene to see what it holds.</p>
  {/if}

  {#if editable}
    <!-- @req FR-112 -->
    <label class="check">
      <input
        type="checkbox"
        checked={show.move_in_black ?? true}
        onchange={(e) =>
          send({ type: "SetMoveInBlack", on: (e.target as HTMLInputElement).checked })}
      />
      Move in black: dark fixtures take colour, position and beam before they light up
    </label>

    <h3>When control fails</h3>
    <div class="toolbar">
      <label>
        Fallback look
        <select
          value={show.fallback ?? ""}
          onchange={chooseFallback}
          disabled={choice.hint !== null}
        >
          <option value="">none</option>
          {#each choice.options as option (option)}
            <option value={option}>{option}</option>
          {/each}
        </select>
      </label>
      <label>
        On a hang without fallback look
        <select value={show.hang_output} onchange={chooseHangOutput}>
          <option value="Hold">keep the last values</option>
          <option value="Zero">send zero</option>
        </select>
      </label>
    </div>
    {#if choice.hint}
      <p class="hint">{choice.hint}</p>
    {/if}
  {/if}
</section>

{#if ask}
  <Confirm
    question={ask.question}
    action={ask.action}
    danger={ask.danger}
    value={ask.value}
    onyes={(typed) => {
      const asked = ask;
      ask = undefined;
      asked?.yes(typed);
    }}
    onno={() => (ask = undefined)}
  />
{/if}

<style>
  /* Shared tokens and base styles: app.css (ADR-0042).
     @req NFR-020: the 44 px touch areas of every control come from app.css. */
  .scenes li {
    gap: var(--pad);
  }
  .scenes li.selected {
    outline: 2px solid var(--accent);
  }
  .pick,
  .noscene {
    display: flex;
    flex: 1;
    min-width: 0;
    justify-content: space-between;
    gap: var(--pad);
    padding: 0;
    background: transparent;
    border: 0;
    text-align: left;
  }
  .mark {
    margin-left: 0.5em;
    font-size: var(--fs-label);
    color: var(--accent);
  }
  .chips,
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-top: var(--gap);
  }
  .chip[aria-pressed="true"] {
    border-color: var(--accent);
    color: var(--accent);
  }
  .parts li {
    flex-wrap: wrap;
    gap: var(--pad);
  }
  .parts .check {
    flex: 1;
    margin: 0;
  }
  .check {
    flex-direction: row;
    align-items: center;
    margin-top: var(--gap);
  }
  .number input {
    width: 5rem;
  }
</style>
