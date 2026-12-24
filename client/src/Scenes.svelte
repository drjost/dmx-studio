<script lang="ts">
  // Scenes: save the look of the selected fixtures, recall it with a fade (US-006, US-007).
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import {
    deleteSceneMessage,
    overwrites,
    recallSceneMessage,
    renameSceneMessage,
    saveError,
    saveSceneMessage,
  } from "./lib/scenes";
  import {
    deleteQuestion,
    fallbackChoice,
    setFallbackMessage,
    setHangOutputMessage,
  } from "./lib/fallback";
  import type { HangOutput } from "./protocol/HangOutput";
  import SceneTiming from "./SceneTiming.svelte";
  import { sceneAnimations } from "./lib/session";

  let {
    show,
    selection,
    send,
  }: { show: State; selection: number[]; send: (message: ClientMessage) => void } = $props();

  let name = $state("");
  let fadeSeconds = $state(2);
  let problem = $state("");
  // The scene whose timing is open.
  let timing = $state("");

  const choice = $derived(fallbackChoice(show.scenes));

  // @req US-029, FR-069
  function chooseFallback(event: Event) {
    const value = (event.target as HTMLSelectElement).value;
    send(setFallbackMessage(value === "" ? null : value));
  }

  // @req US-030, FR-083
  function chooseHangOutput(event: Event) {
    send(setHangOutputMessage((event.target as HTMLSelectElement).value as HangOutput));
  }

  // @req US-006, FR-012, FR-015
  function save(event: SubmitEvent) {
    event.preventDefault();
    const error = saveError(name, selection);
    if (error) {
      problem = error;
      return;
    }
    if (overwrites(name, show.scenes) && !confirm(`Replace the scene "${name.trim()}"?`)) return;
    problem = "";
    send(saveSceneMessage(name, selection, fadeSeconds));
    name = "";
  }

  // @req FR-015
  function rename(from: string) {
    const to = prompt(`New name for the scene "${from}"`, from);
    if (to !== null && to.trim() !== "" && to.trim() !== from) send(renameSceneMessage(from, to));
  }

  // @req FR-015, FR-084
  function remove(scene: string) {
    if (confirm(deleteQuestion(scene, show.fallback))) send(deleteSceneMessage(scene));
  }
</script>

<section>
  <h2>Scenes</h2>
  <form onsubmit={save}>
    <label class="wide">Name <input bind:value={name} placeholder="scene name" /></label>
    <label class="number">
      Fade (s)
      <input type="number" min="0" max="600" step="0.1" bind:value={fadeSeconds} />
    </label>
    <button type="submit">Save selected fixtures</button>
  </form>
  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}
  {#if show.scenes.length === 0}
    <p class="empty">No scenes yet. Select fixtures, set their values and save them as a scene.</p>
  {:else}
    <ul class="list scenes">
      {#each show.scenes as scene (scene.name)}
        <li>
          <!-- @req US-007, FR-013 -->
          <button class="recall" onclick={() => send(recallSceneMessage(scene.name))}>
            <span class="grow">{scene.name}</span>
            <span class="meta">{scene.fade_ms / 1000} s</span>
          </button>
          <!-- @req FR-442, FR-110, FR-111, FR-112 -->
          <button onclick={() => (timing = timing === scene.name ? "" : scene.name)}>
            Timing{sceneAnimations(scene).length > 0
              ? ` · ${sceneAnimations(scene).length} anim.`
              : ""}
          </button>
          <button onclick={() => rename(scene.name)}>Rename</button>
          <button class="danger" onclick={() => remove(scene.name)}>Delete</button>
          {#if timing === scene.name}
            <SceneTiming {scene} {send} close={() => (timing = "")} />
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <!-- @req FR-112 -->
  <label class="check">
    <input
      type="checkbox"
      checked={show.move_in_black ?? true}
      onchange={(e) => send({ type: "SetMoveInBlack", on: (e.target as HTMLInputElement).checked })}
    />
    Move in black: dark fixtures take colour, position and beam before they light up
  </label>

  <h3>When control fails</h3>
  <div class="toolbar">
    <label>
      Fallback look
      <select value={show.fallback ?? ""} onchange={chooseFallback} disabled={choice.hint !== null}>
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
</section>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042).
     @req NFR-020: the 44 px touch areas of every control come from app.css. */
  form {
    margin-bottom: var(--gap);
  }
  .wide {
    flex: 1 1 9rem;
  }
  .number input {
    width: 5rem;
  }
  .recall {
    flex: 1;
    min-width: 0;
    justify-content: space-between;
    gap: var(--pad);
    padding: 0;
    background: transparent;
    border: 0;
    text-align: left;
  }
  .recall:hover:not(:disabled) .grow {
    color: var(--accent);
  }
  .scenes li {
    flex-wrap: wrap;
  }
  .check {
    flex-direction: row;
    align-items: center;
    margin-top: var(--gap);
  }
  .scenes li > button:not(.recall) {
    min-height: 24px;
    padding: 0 8px;
    font-size: var(--fs-small);
  }
</style>
