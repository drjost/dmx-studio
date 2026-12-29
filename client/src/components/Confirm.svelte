<script lang="ts">
  // A question asked in the page, in place of a browser dialog (FR-1485).
  let {
    question,
    action,
    danger = false,
    value,
    onyes,
    onno,
  }: {
    question: string;
    /** The label of the confirming button. */
    action: string;
    /** Whether the action destroys something. */
    danger?: boolean;
    /** A name to type, starting with this one. */
    value?: string;
    onyes: (value: string) => void;
    onno: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let typed = $state(value ?? "");

  const id = $props.id();
  let box: HTMLElement | undefined = $state();

  function focus(node: HTMLElement) {
    node.focus();
  }

  // Before every other listener: Escape closes only the question, and Tab
  // stays in the box.
  // @req FR-1485
  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.stopPropagation();
      onno();
    } else if (event.key === "Tab" && box) {
      const items = [...box.querySelectorAll<HTMLElement>("input, button")];
      const at = items.indexOf(document.activeElement as HTMLElement);
      const next = at + (event.shiftKey ? -1 : 1);
      if (at >= 0 && next >= 0 && next < items.length) return;
      event.preventDefault();
      items.at(event.shiftKey ? -1 : 0)?.focus();
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    onyes(typed);
  }
</script>

<svelte:window onkeydowncapture={keydown} />

<div
  class="shade"
  role="presentation"
  onpointerdown={(e) => e.target === e.currentTarget && onno()}
>
  <div
    class="box"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby={`${id}-question`}
    tabindex="-1"
    bind:this={box}
  >
    <form onsubmit={submit}>
      {#if value === undefined}
        <p id={`${id}-question`}>{question}</p>
      {:else}
        <label>
          <span id={`${id}-question`}>{question}</span>
          <input bind:value={typed} required {@attach focus} />
        </label>
      {/if}
      <div class="actions">
        <button type="button" onclick={onno} {@attach value === undefined ? focus : undefined}>
          Cancel
        </button>
        <button type="submit" class={danger ? "danger solid" : "primary"}>{action}</button>
      </div>
    </form>
  </div>
</div>

<style>
  .shade {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--pad);
    background: var(--scrim);
  }
  .box {
    width: min(420px, 100%);
    box-sizing: border-box;
    padding: var(--pad);
    background: var(--surface);
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    color: var(--text);
  }
  form,
  label {
    width: 100%;
  }
  p {
    margin: 0;
  }
  .actions {
    width: 100%;
  }
</style>
