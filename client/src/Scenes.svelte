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

  let {
    show,
    selection,
    send,
  }: { show: State; selection: number[]; send: (message: ClientMessage) => void } = $props();

  let name = $state("");
  let fadeSeconds = $state(2);
  let problem = $state("");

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
    <label>Name <input bind:value={name} placeholder="scene name" /></label>
    <label>
      Fade (s)
      <input type="number" min="0" max="600" step="0.1" bind:value={fadeSeconds} />
    </label>
    <button type="submit">Save selected fixtures</button>
  </form>
  {#if problem}
    <p class="problem" role="alert">{problem}</p>
  {/if}
  {#if show.scenes.length === 0}
    <p>No scenes yet. Select fixtures, set their values and save them as a scene.</p>
  {:else}
    <ul>
      {#each show.scenes as scene (scene.name)}
        <li>
          <!-- @req US-007, FR-013 -->
          <button class="recall" onclick={() => send(recallSceneMessage(scene.name))}>
            {scene.name}
            <small>{scene.fade_ms / 1000} s</small>
          </button>
          <button onclick={() => rename(scene.name)}>Rename</button>
          <button onclick={() => remove(scene.name)}>Delete</button>
        </li>
      {/each}
    </ul>
  {/if}

  <h3>When control fails</h3>
  <div class="fallback">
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
    <p>{choice.hint}</p>
  {/if}
</section>

<style>
  section {
    padding: 0.5rem 1rem;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: end;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }
  .fallback {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  /* @req NFR-009 */
  input,
  select,
  button {
    min-height: 44px;
    font-size: 1rem;
  }
  ul {
    list-style: none;
    padding: 0;
    display: grid;
    gap: 0.5rem;
  }
  li {
    display: flex;
    gap: 0.5rem;
  }
  .recall {
    flex: 1;
    text-align: left;
    display: flex;
    justify-content: space-between;
  }
  .problem {
    background: #622;
    padding: 0.5rem;
  }
</style>
