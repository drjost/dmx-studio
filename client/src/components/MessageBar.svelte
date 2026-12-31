<script lang="ts">
  // The one message bar at the bottom of the shell (ADR-0187, prototype
  // docs/prototypes/message-bar): one message, the signs of the states that
  // still hold, and the history.
  import { measured } from "../lib/measure";
  import { fitSigns, messages, type Message, type StateMessage } from "../lib/messages.svelte";

  let {
    layout,
    measure,
  }: {
    layout: "wide" | "phone";
    /** For tests: the widths of the signs and the room for them. */
    measure?: { widths: number[]; room: number } | undefined;
  } = $props();

  const current = $derived(messages.current);
  const signs = $derived(messages.signs);
  const open = $derived(messages.historyOpen);
  const history = $derived(messages.history);
  const urgent = $derived(
    current !== null &&
      (current.kind === "error" ||
        (current.kind === "state" && (current as StateMessage).emergency)),
  );

  let width = $state(0);
  let historyButton: HTMLButtonElement | undefined = $state();
  let sizes: HTMLElement | undefined = $state();
  let widths: number[] = $state([]);

  $effect(() => {
    void signs;
    void width;
    widths = [...(sizes?.children ?? [])].map((e) => (e as HTMLElement).offsetWidth + 6);
  });

  // @req FR-1617, FR-1619
  const fitted = $derived.by(() => {
    if (measure) return fitSigns(signs, measure.widths, measure.room);
    if (width === 0) return { shown: signs, more: 0 };
    // The message keeps a part of the bar; "History" keeps its own.
    const message = current ? Math.min(260, width * 0.35) : 0;
    return fitSigns(signs, widths, width - message - (historyButton?.offsetWidth ?? 0) - 24);
  });

  /** The symbol and colour of a meaning (FR-1482). */
  function tone(m: Message): "ok" | "info" | "danger" | "blackout" | "accent" | "warn" {
    if (m.kind === "confirm") return "ok";
    if (m.kind === "hint") return "info";
    if (m.kind === "error") return "danger";
    const id = (m as StateMessage).id;
    if (id === "blackout") return "blackout";
    if (id === "freeze") return "accent";
    return id === "connection" || id === "output" ? "danger" : "warn";
  }
  const SYMBOLS = {
    ok: "✓",
    info: "ⓘ",
    danger: "!",
    blackout: "●",
    accent: "❄",
    warn: "⚠",
  };

  const time = (at: number) =>
    new Date(at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });

  function press(event: MouseEvent) {
    messages.press();
    // Pressed by key: the focus stays in the bar although the button goes.
    if (event.detail === 0 && !messages.current) historyButton?.focus();
  }

  let wrap: HTMLElement | undefined = $state();

  // @req FR-1618
  function outside(event: MouseEvent) {
    if (!messages.historyOpen) return;
    const path = event.composedPath();
    if (wrap && path.includes(wrap)) return;
    // "Messages" of More opens the history.
    if (path.some((e) => e instanceof Element && e.hasAttribute("data-history"))) return;
    messages.openHistory(false);
  }
  function escape(event: KeyboardEvent) {
    if (event.key !== "Escape" || !messages.historyOpen) return;
    event.preventDefault();
    messages.openHistory(false);
    historyButton?.focus();
  }
  const focus = (node: HTMLElement) => node.focus();
</script>

<svelte:window onclick={outside} onkeydown={escape} />

{#snippet entry(m: Message)}
  <li>
    <span class={["symbol", tone(m)]} aria-hidden="true">{SYMBOLS[tone(m)]}</span>
    <span>{m.text}</span>
    <time datetime={new Date(m.at).toISOString()}>{time(m.at)}</time>
  </li>
{/snippet}

<div class={["wrap", layout]} bind:this={wrap}>
  {#if open}
    <!-- @req FR-1618, FR-1619 -->
    <div class="history" role="dialog" aria-label="History" tabindex="-1" {@attach focus}>
      {#if history.active.length > 0}
        <h3>Now</h3>
        <ul>
          {#each history.active as m (m.id)}
            {@render entry(m)}
          {/each}
        </ul>
      {/if}
      <h3>Earlier</h3>
      <ul>
        {#each history.earlier as m, i (i)}
          {@render entry(m)}
        {:else}
          <li class="none">No earlier message.</li>
        {/each}
      </ul>
    </div>
  {/if}

  <!-- @req FR-1613, FR-1619 -->
  <div
    class={["msgbar", layout]}
    role="region"
    aria-label="Messages"
    hidden={layout === "phone" && !current && signs.length === 0}
    {@attach measured((bar) => (width = bar.clientWidth))}
  >
    <div class="live" role={urgent ? "alert" : "status"}>
      {#if current}
        <!-- @req FR-1614 -->
        <button
          type="button"
          class={["message", tone(current), { emergency: urgent && current.kind === "state" }]}
          title={current.text}
          onclick={press}
        >
          <span class="symbol" aria-hidden="true">{SYMBOLS[tone(current)]}</span>
          <span class="text">{current.text}</span>
        </button>
      {/if}
    </div>
    {#if current?.action}
      <button type="button" class="action" onclick={current.action.run}>
        {current.action.label}
      </button>
    {/if}
    <!-- @req FR-1616, FR-1617 -->
    {#each fitted.shown as state (state.id)}
      <button
        type="button"
        class={["sign", tone(state)]}
        title={state.text}
        aria-label={state.sign}
        onclick={() => messages.showState(state.id)}
      >
        <span class="symbol" aria-hidden="true">{SYMBOLS[tone(state)]}</span>
        {state.sign}
      </button>
    {/each}
    {#if fitted.more > 0}
      <button
        type="button"
        class="sign"
        aria-label={`+${fitted.more} more states`}
        onclick={() => messages.openHistory()}
      >
        +{fitted.more}
      </button>
    {/if}
    <button
      type="button"
      class="toggle"
      aria-expanded={open}
      bind:this={historyButton}
      onclick={() => messages.openHistory(!open)}
    >
      History
    </button>
    {#if width > 0 && !measure}
      <div class="sizes" aria-hidden="true" bind:this={sizes}>
        {#each signs as state (state.id)}
          <span class="sign"><span class="symbol">{SYMBOLS[tone(state)]}</span> {state.sign}</span>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .wrap {
    position: relative;
  }
  /* @req FR-1613: at most 32 px with a mouse and 44 px by touch, one line. */
  .msgbar {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    box-sizing: border-box;
    padding: 0 8px;
    overflow: hidden;
    background: var(--surface);
    border-top: 1px solid var(--line);
    font-size: var(--fs-small);
  }
  .msgbar[hidden] {
    display: none;
  }
  /* @req FR-1619: two lines on the phone. */
  .msgbar.phone {
    height: 44px;
  }
  @media (pointer: coarse) {
    .msgbar {
      height: 44px;
    }
  }
  .live {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
  }
  .msgbar button {
    flex-shrink: 0;
    min-height: 0;
    height: 26px;
    padding: 0 8px;
    font-size: var(--fs-small);
  }
  @media (pointer: coarse) {
    .msgbar button {
      height: 40px;
    }
  }
  .msgbar .message {
    flex-shrink: 1;
    min-width: 0;
    max-width: 100%;
    justify-content: flex-start;
    border-color: transparent;
    background: transparent;
    font-weight: 500;
    text-align: left;
  }
  .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .msgbar.phone .message {
    height: 40px;
    line-height: 1.25;
  }
  .msgbar.phone .text {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    white-space: normal;
  }
  .msgbar .toggle[aria-expanded="true"] {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .symbol {
    flex-shrink: 0;
  }
  .ok .symbol,
  .symbol.ok {
    color: var(--ok);
  }
  .info .symbol,
  .symbol.info {
    color: var(--info);
  }
  .symbol.danger {
    color: var(--danger);
  }
  .symbol.blackout {
    color: var(--blackout);
  }
  .symbol.accent {
    color: var(--accent-bright);
  }
  .symbol.warn {
    color: var(--warn-text);
  }
  /* Errors and emergency states. @req FR-1484 */
  .msgbar .danger {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .msgbar .blackout {
    background: var(--blackout-on);
    color: var(--white);
  }
  .msgbar .blackout .symbol {
    color: var(--white);
  }
  .msgbar .accent {
    background: var(--accent-bg);
    color: var(--accent-bright);
  }
  .msgbar .warn {
    background: var(--warn-bg);
    color: var(--warn-text);
  }
  .sizes {
    position: absolute;
    visibility: hidden;
    pointer-events: none;
    display: flex;
    top: 0;
    left: 0;
  }
  .sizes .sign {
    flex-shrink: 0;
    display: inline-flex;
    gap: 6px;
    padding: 0 9px;
    font-weight: 600;
    white-space: nowrap;
  }
  .history {
    position: absolute;
    right: 0;
    bottom: 100%;
    width: min(440px, 100vw);
    max-height: min(420px, 60vh);
    overflow: auto;
    box-sizing: border-box;
    padding: 4px 0 8px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: 10px 10px 0 0;
    box-shadow: 0 -8px 30px var(--shadow);
  }
  .wrap.phone .history {
    left: 0;
    width: auto;
  }
  h3 {
    margin: 0;
    padding: 8px 14px 4px;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    grid-template-columns: 14px 1fr auto;
    gap: 10px;
    padding: 6px 14px;
    font-size: var(--fs-button);
  }
  li + li {
    border-top: 1px solid var(--line-soft);
  }
  li.none {
    display: block;
    color: var(--muted);
  }
  time {
    font-family: var(--mono);
    font-size: var(--fs-small);
    color: var(--faint);
  }
</style>
