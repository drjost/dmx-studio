<script lang="ts">
  // Groups: save the selection as a group, select it in one tap, rename,
  // change and delete it (US-024). The engine renames and deletes (ADR-0050).
  import type { ClientMessage } from "./protocol/ClientMessage";
  import type { State } from "./protocol/State";
  import { deleteGroupQuestion, selectGroup } from "./lib/groups";

  let {
    show,
    selection,
    send,
    select,
  }: {
    show: State;
    selection: number[];
    send: (message: ClientMessage) => void;
    select: (fixtures: number[]) => void;
  } = $props();

  let name = $state("");

  // @req FR-051
  function save(event: SubmitEvent) {
    event.preventDefault();
    send({ type: "SaveGroup", name, fixtures: selection });
    name = "";
  }

  // @req FR-055
  function rename(from: string) {
    const to = prompt(`New name for the group "${from}"`, from);
    if (to !== null && to.trim() !== from) send({ type: "RenameGroup", from, to });
  }

  // @req FR-056
  function remove(group: string) {
    const question = deleteGroupQuestion(group, show.layouts, []);
    if (question === null) send({ type: "DeleteGroup", name: group, confirmed: false });
    else if (confirm(question)) send({ type: "DeleteGroup", name: group, confirmed: true });
  }
</script>

<section>
  <h2>Groups</h2>
  <form onsubmit={save}>
    <label class="wide">Name <input bind:value={name} placeholder="group name" /></label>
    <button type="submit" disabled={selection.length === 0}>Save selected fixtures</button>
  </form>
  {#if show.groups.length === 0}
    <p class="empty">No groups yet. Select fixtures and save them as a group.</p>
  {:else}
    <ul class="list groups">
      {#each show.groups as group (group.name)}
        <li>
          <!-- @req FR-052 -->
          <button class="pick" onclick={() => select(selectGroup(show.groups, group.name))}>
            <span class="grow">{group.name}</span>
            <span class="meta">{group.fixtures.length} fixtures</span>
          </button>
          <!-- @req FR-055 -->
          <button
            disabled={selection.length === 0}
            title="Make the selected fixtures the group, in the order of selection"
            onclick={() =>
              send({ type: "SetGroupFixtures", name: group.name, fixtures: selection })}
          >
            Set to selection
          </button>
          <button onclick={() => rename(group.name)}>Rename</button>
          <button class="danger" onclick={() => remove(group.name)}>Delete</button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042). */
  form {
    margin-bottom: var(--gap);
  }
  .wide {
    flex: 1 1 9rem;
  }
  .pick {
    flex: 1;
    min-width: 0;
    justify-content: space-between;
    gap: var(--pad);
    padding: 0;
    background: transparent;
    border: 0;
    text-align: left;
  }
  .pick:hover:not(:disabled) .grow {
    color: var(--accent);
  }
  .groups li > button:not(.pick) {
    min-height: 24px;
    padding: 0 8px;
    font-size: var(--fs-small);
  }
</style>
