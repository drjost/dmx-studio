<script lang="ts">
  // The timing of one scene: own delay and fade per attribute type, the
  // curve, move in black, and the animations it starts (US-043 to US-045,
  // ADR-0049).
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { Scene } from "./protocol/Scene";
  import type { SceneTiming } from "./protocol/SceneTiming";
  import { untrack } from "svelte";
  import { duration, seconds } from "./lib/animations";
  import { sceneAnimations } from "./lib/session";

  let {
    scene,
    send,
    close,
  }: { scene: Scene; send: (message: ClientMessage) => void; close: () => void } = $props();

  type Kind = "intensity" | "colour" | "position" | "beam";
  const KINDS: Kind[] = ["intensity", "colour", "position", "beam"];

  function initial(): Record<Kind, { own: boolean; delay: number; fade: number }> {
    const timing = scene.timing;
    const fade = scene.fade_ms / 1000;
    const entry = (kind: Kind) => {
      const split = timing?.[kind] ?? null;
      return split
        ? { own: true, delay: seconds(split.delay), fade: seconds(split.fade) }
        : { own: false, delay: 0, fade };
    };
    return {
      intensity: entry("intensity"),
      colour: entry("colour"),
      position: entry("position"),
      beam: entry("beam"),
    };
  }

  let splits = $state(initial());
  // The editor starts from the timing of the scene when it opens.
  let curve = $state(untrack(() => scene.timing?.curve ?? "Linear"));
  let noMoveInBlack = $state(untrack(() => scene.timing?.no_move_in_black ?? false));

  // @req FR-110, FR-111, FR-112
  function save() {
    const split = (kind: Kind) =>
      splits[kind].own
        ? { delay: duration(splits[kind].delay), fade: duration(splits[kind].fade) }
        : null;
    const timing: SceneTiming = {
      intensity: split("intensity"),
      colour: split("colour"),
      position: split("position"),
      beam: split("beam"),
      curve,
      no_move_in_black: noMoveInBlack,
    };
    send({ type: "SetSceneTiming", scene: scene.name, timing });
    close();
  }
</script>

<div class="timing" role="group" aria-label="Timing of {scene.name}">
  <table>
    <thead>
      <tr><th>Type</th><th>Own time</th><th>Delay (s)</th><th>Fade (s)</th></tr>
    </thead>
    <tbody>
      {#each KINDS as kind (kind)}
        <tr>
          <td>{kind}</td>
          <td><input type="checkbox" bind:checked={splits[kind].own} /></td>
          <td>
            <input
              type="number"
              min="0"
              step="0.1"
              bind:value={splits[kind].delay}
              disabled={!splits[kind].own}
            />
          </td>
          <td>
            <input
              type="number"
              min="0"
              step="0.1"
              bind:value={splits[kind].fade}
              disabled={!splits[kind].own}
            />
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
  <div class="row">
    <label>
      Curve
      <select bind:value={curve}>
        <option value="Linear">linear</option>
        <option value="SCurve">S-curve</option>
      </select>
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={noMoveInBlack} />
      No move in black
    </label>
  </div>
  {#if sceneAnimations(scene).length > 0}
    <ul class="list" aria-label="Animations of {scene.name}">
      {#each sceneAnimations(scene) as a (a.name)}
        <li>
          <span class="grow">{a.name}</span>
          <!-- @req FR-442 -->
          <button
            class="danger"
            onclick={() => send({ type: "RemoveSceneAnimation", scene: scene.name, name: a.name })}
          >
            Remove
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="row">
    <button type="button" class="primary" onclick={save}>Save timing</button>
    <button type="button" onclick={close}>Cancel</button>
  </div>
</div>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  .timing {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    width: 100%;
    padding: var(--pad);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  table {
    border-collapse: collapse;
    font-size: var(--fs-small);
  }
  th {
    color: var(--muted);
    font-weight: normal;
    text-align: left;
  }
  td input[type="number"] {
    width: 4.5rem;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--gap);
  }
  .check {
    flex-direction: row;
    align-items: center;
  }
</style>
