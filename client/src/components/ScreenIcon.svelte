<script lang="ts">
  import type { Screen } from "../lib/shell";
  // @req FR-1633
  const paths: Record<Screen | "Menu" | "Notifications", string> = {
    Live: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
    Channels: "M6 4v16M12 4v16M18 4v16M4 14h4M10 8h4M16 12h4",
    Setup: "M4 4h16v6H4zM4 14h16v6H4zM7 7h1M7 17h1M16 7h1M16 17h1",
    "Signal flow": "M2 9h6v6H2zM16 3h6v6h-6zM16 15h6v6h-6zM8 12h4V6h4M12 12v6h4",
    Effects: "M2 12h4l3-9 5 18 3-9h5",
    Menu: "M3 5h18M3 12h18M3 19h18",
    Notifications: "M5 10a7 7 0 0 1 14 0v4l2 4H3l2-4zM10 21h4",
  };
  let { name }: { name: Screen | "Menu" | "Notifications" } = $props();
</script>

<svg
  aria-hidden="true"
  width="21"
  height="21"
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
>
  <path d={paths[name]} />
</svg>
