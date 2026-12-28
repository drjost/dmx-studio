<script lang="ts">
  // Settings › Scenes: whether buttons may save scenes (FR-1065).
  import { buttonsSaveMessage } from "../../lib/scenes";
  import type { ClientMessage } from "../../protocol/ClientMessage";
  import type { State } from "../../protocol/State";

  let { show, send }: { show: State; send: (message: ClientMessage) => void } = $props();
</script>

<!-- @req FR-1065 -->
<section>
  <h2>Scenes</h2>
  <label class="check">
    <input
      type="checkbox"
      checked={show.buttons_save ?? false}
      onchange={(e) => send(buttonsSaveMessage((e.target as HTMLInputElement).checked))}
    />
    Buttons may save scenes: a button with “Save current scene” saves after a hold of 1 s
  </label>
</section>

<style>
  .check {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: var(--pad);
  }
</style>
