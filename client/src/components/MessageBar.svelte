<script lang="ts">
  // The one message bar at the bottom of the shell (ADR-0187, prototype
  // docs/prototypes/message-bar): one message, the signs of the states that
  // still hold, and the history.
  import { untrack } from "svelte";
  import { measured } from "../lib/measure";
  import {
    divideBar,
    fitSigns,
    messages,
    type Message,
    type StateMessage,
  } from "../lib/messages.svelte";

  let {
    layout,
    measure,
  }: {
    layout: "wide" | "phone";
    /** For tests: the widths of the signs and the room for them. */
    measure?: { widths: number[]; room: number; action?: number } | undefined;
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
  /** The widths of the signs, then that of the action button. */
  let widths: number[] = $state([]);

  $effect(() => {
    void signs;
    void width;
    void current?.action?.label;
    widths = [...(sizes?.children ?? [])].map((e) => (e as HTMLElement).offsetWidth);
  });

  // @req FR-1617, FR-1619
  const divided = $derived.by(() => {
    const whole = { action: true, message: 0 };
    if (measure) return { ...whole, ...fitSigns(signs, measure.widths, measure.room) };
    if (width === 0) return { ...whole, shown: signs, more: 0 };
    const result = divideBar({
      width,
      history: historyButton?.offsetWidth ?? 0,
      action: current?.action ? (widths[signs.length] ?? 0) : 0,
      signs: signs.map((s, i) => ({ state: s, emergency: s.emergency, width: widths[i] ?? 0 })),
      phone: layout === "phone",
      idle: !current,
    });
    return { ...result, shown: result.shown.map((s) => s.state) };
  });
  const hidden = $derived(layout === "phone" && !current && signs.length === 0);

  // A number that counts is announced only when its message appears.
  const ticking = $derived(
    current?.kind === "state" && (current.id === "countdown" || current.id === "grandmaster")
      ? current.id
      : null,
  );
  const spoken = $derived(ticking ? untrack(() => current?.text) : undefined);

  /** The symbol and colour of a meaning (FR-1482). */
  function tone(m: Message): "ok" | "info" | "danger" | "blackout" | "accent" | "warn" {
    if (m.kind === "confirm") return "ok";
    if (m.kind === "hint") return "info";
    if (m.kind === "error") return "danger";
    const id = m.id;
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
  /** States that share a colour and yet are told apart by their symbol alone. */
  const OWN: Record<string, string> = {
    grandmaster: "◐",
    preparing: "⟳",
    flashing: "↯",
    refused: "✕",
  };
  const symbol = (m: Message) => OWN[m.id ?? ""] ?? SYMBOLS[tone(m)];

  const time = (at: number) =>
    new Date(at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });

  function press(event: MouseEvent) {
    messages.press();
    // Pressed by key: the focus stays in the bar although the button goes.
    if (event.detail === 0 && !messages.current && !hidden) historyButton?.focus();
  }

  function pressSign(event: MouseEvent, id: string) {
    messages.showState(id);
    // The sign becomes the message and goes.
    if (event.detail === 0) historyButton?.focus();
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
  // Before every other listener: Escape closes only the history.
  function escape(event: KeyboardEvent) {
    if (event.key !== "Escape" || !messages.historyOpen) return;
    event.preventDefault();
    event.stopPropagation();
    messages.openHistory(false);
    if (!hidden) historyButton?.focus();
  }
  const focus = (node: HTMLElement) => node.focus();
</script>

<svelte:window onclickcapture={outside} onkeydowncapture={escape} />

{#snippet entry(m: Message)}
  <li>
    <span class={["symbol", `tone-${tone(m)}`]} aria-hidden="true">{symbol(m)}</span>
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
    {hidden}
    {@attach measured((bar) => (width = bar.clientWidth))}
  >
    <div
      class="live"
      role={urgent ? "alert" : "status"}
      style:min-width={divided.message
        ? `min(${divided.message - 2}px, ${layout === "phone" ? 45 : 35}%)`
        : undefined}
    >
      {#if current}
        <!-- @req FR-1614 -->
        <button
          type="button"
          class={[
            "message",
            `tone-${tone(current)}`,
            { emergency: urgent && current.kind === "state" },
          ]}
          title={current.text}
          onclick={press}
        >
          <span class="symbol" aria-hidden="true">{symbol(current)}</span>
          <span class="text" aria-hidden={spoken ? "true" : undefined}>{current.text}</span>
          {#if spoken}<span class="visually-hidden">{spoken}</span>{/if}
        </button>
      {/if}
    </div>
    {#if current?.action && divided.action}
      <button
        type="button"
        class="action"
        title={current.action.label}
        aria-label={current.action.label}
        onclick={current.action.run}
      >
        <span class="text">{current.action.label}</span>
      </button>
    {/if}
    <!-- @req FR-1616, FR-1617 -->
    {#snippet signText(state: StateMessage)}
      <span class="symbol" aria-hidden="true">{symbol(state)}</span>
      {state.emergency ? state.sign : state.percent}
    {/snippet}
    {#each divided.shown as state (state.id)}
      <button
        type="button"
        class={["sign", `tone-${tone(state)}`]}
        title={state.sign}
        aria-label={state.sign}
        onclick={(event) => pressSign(event, state.id)}
      >
        {@render signText(state)}
      </button>
    {/each}
    {#if divided.more > 0}
      <button
        type="button"
        class="sign"
        aria-label={`+${divided.more} more states`}
        onclick={() => messages.openHistory()}
      >
        +{divided.more}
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
          <span class="sign">{@render signText(state)}</span>
        {/each}
        {#if current?.action}
          <span class="action">{current.action.label}</span>
        {/if}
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
    gap: 4px;
    padding: 0 4px;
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
  .msgbar .action {
    flex-shrink: 1;
    min-width: 36px;
  }
  .msgbar.phone .action {
    min-width: 22px;
    padding: 0 4px;
  }
  .msgbar.phone .sign {
    min-width: 28px;
    padding: 0 6px;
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
  .msgbar.phone .message .text {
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
  /* Only the symbol carries the colour of its meaning. @req FR-1482, FR-1613 */
  .symbol {
    flex-shrink: 0;
  }
  .tone-ok .symbol,
  .symbol.tone-ok {
    color: var(--ok);
  }
  .tone-info .symbol,
  .symbol.tone-info {
    color: var(--info);
  }
  /* An error, a lost connection and output off. @req FR-1484 */
  .tone-danger .symbol,
  .symbol.tone-danger {
    color: var(--danger);
  }
  .tone-blackout .symbol,
  .symbol.tone-blackout {
    color: var(--blackout);
  }
  .tone-accent .symbol,
  .symbol.tone-accent {
    color: var(--accent-bright);
  }
  .tone-warn .symbol,
  .symbol.tone-warn {
    color: var(--warn-text);
  }
  /* Clipped, so that the measured row never makes the page scroll sideways. */
  .sizes {
    position: absolute;
    top: 0;
    left: 0;
    width: 0;
    height: 0;
    overflow: hidden;
    visibility: hidden;
    pointer-events: none;
    display: flex;
  }
  .sizes > span {
    flex-shrink: 0;
    display: inline-flex;
    gap: 6px;
    padding: 0 8px;
    border: 1px solid transparent;
    font-weight: 600;
    white-space: nowrap;
  }
  .msgbar.phone .sizes .sign {
    min-width: 28px;
    padding: 0 6px;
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
