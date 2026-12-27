<script lang="ts">
  // A text with the searched part highlighted.
  let {
    text,
    needle = "",
    whole = false,
  }: { text: string; needle?: string; whole?: boolean } = $props();

  const at = $derived(needle ? text.toLowerCase().indexOf(needle) : -1);
</script>

<!-- @req FR-1022 -->
{#if whole}<mark>{text}</mark>{:else if at >= 0}{text.slice(0, at)}<mark>
    {text.slice(at, at + needle.length)}
  </mark>{text.slice(at + needle.length)}{:else}{text}{/if}

<style>
  mark {
    background: #5a4a12;
    color: inherit;
    border-radius: 3px;
  }
</style>
