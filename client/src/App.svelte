<script lang="ts">
  // The shell (ADR-0063): the wide layout from 1024 px with the screens in the
  // top bar, the phone layout below with tabs, masters bar and More. Screens
  // are registered in `screens/index.ts`; their names live in `lib/shell.ts`.
  import { onDestroy, setContext } from "svelte";
  import MasterMark from "./components/MasterMark.svelte";
  import { NOTICE_MS, onNotice } from "./lib/notice";
  import type { State } from "./protocol/State";
  import type { FixtureType } from "./protocol/FixtureType";
  import type { Found } from "./protocol/Found";
  import { Connection, serverUrl, type ProjectList, type Status } from "./lib/connection";
  import { valueWatch } from "./lib/valuewatch";
  import Locate from "./Locate.svelte";
  import {
    ScreenKeeper,
    countdownText,
    deviceId,
    masterView,
    randomDeviceId,
    type MasterStatus,
    type WakeLock,
  } from "./lib/master";
  import Masters from "./Masters.svelte";
  import PhoneMore from "./phone/PhoneMore.svelte";
  import { PHONE_SCREENS } from "./phone";
  import {
    PHONE_ICONS,
    drawnWide,
    phoneBack,
    phoneHeader,
    phoneOutputText,
    phoneSubtitle,
    phoneTempo,
  } from "./lib/phone";
  import { MidiRouter, resumeMidi } from "./lib/midi";
  import { SCREENS } from "./screens";
  import { WINDOW_LAYOUT, type ScreenContext, type WindowLayout } from "./screens/context";
  import type { ChannelsReport } from "./protocol/ChannelsReport";
  import type { EffectPreviewReport } from "./protocol/EffectPreviewReport";
  import type { FlowReport } from "./protocol/FlowReport";
  import type { NetworkStatus } from "./protocol/NetworkStatus";
  import type { NodeList } from "./protocol/NodeList";
  import type { DeviceTraffic } from "./protocol/DeviceTraffic";
  import { followTarget } from "./lib/network";
  import {
    OUTPUT_TARGET,
    PHONE_TABS,
    SHOW_MENU,
    WIDE_SCREENS,
    frame,
    layoutFor,
    moreTarget,
    notices,
    outputState,
    outputStateShort,
    panelMode,
    runningCount,
    type MoreItem,
    type PhoneTab,
    type View,
  } from "./lib/shell";

  let show: State | undefined = $state();
  let error = $state("");
  // @req FR-1409
  let toast = $state("");
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(
    onNotice((text) => {
      toast = text;
      clearTimeout(toastTimer);
      toastTimer = setTimeout(() => (toast = ""), NOTICE_MS);
    }),
  );
  let status = $state<Status>("connecting");
  let projects: ProjectList | undefined = $state();
  let flowReport: FlowReport | undefined = $state();
  let channelsReport: ChannelsReport | undefined = $state();
  let effectPreview: EffectPreviewReport | undefined = $state();
  let effectMoved: { from: string; to: string | null } | undefined = $state();
  let effectLibrary: string[] | undefined = $state();
  let selection: number[] = $state([]);
  let width = $state(360);
  let height = $state(640);

  // The fixture library's answers (ADR-0045).
  let found: Found | undefined = $state();
  let manufacturers: string[] = $state([]);
  let opened: FixtureType | undefined = $state();

  // The master role of this device (US-031, ADR-0051).
  let master: MasterStatus | undefined = $state();
  let previousMaster: MasterStatus | null = $state(null);
  // The node list and the network settings of the server (US-034, US-022).
  let nodes: NodeList | undefined = $state();
  // @req FR-1507
  let traffic: DeviceTraffic[] | undefined = $state();
  let network: NetworkStatus | undefined = $state();
  let networkAt = $state(0);
  let newPortUnreachable = $state(false);
  let masterAt = $state(0);
  let now = $state(Date.now());
  let visible = $state(document.visibilityState === "visible");
  const screen = new ScreenKeeper((navigator as Navigator & { wakeLock?: WakeLock }).wakeLock);

  /** The device ID kept in the browser; a new one if storage is refused. */
  function ownDeviceId(): string {
    try {
      return deviceId(window.localStorage, randomDeviceId);
    } catch {
      return randomDeviceId();
    }
  }

  const connection = new Connection(
    serverUrl(window.location),
    {
      state: (s) => (show = s),
      error: (e) => (error = e),
      status: (s) => {
        status = s;
        // @req FR-1468, FR-011
        if (s === "connected") valueWatch.reconnected();
      },
      projects: (p) => (projects = p),
      // @req FR-374
      flow: (r) => (flowReport = r),
      // @req FR-1468
      values: (r) => valueWatch.receive(r),
      // @req FR-337
      channels: (r) => (channelsReport = r),
      // @req FR-999
      effectPreview: (r) => (effectPreview = r),
      effectPreviewMoved: (from, to) => (effectMoved = { from, to }),
      effectLibrary: (names) => (effectLibrary = names),
      // @req FR-085, FR-087, FR-088, FR-090
      nodes: (n) => (nodes = n),
      // @req FR-1507
      traffic: (t) => (traffic = t),
      // @req FR-045, FR-046
      network: (n) => {
        network = n;
        networkAt = Date.now();
        void follow(n);
      },
      // @req FR-073, FR-074, FR-076
      master: (m) => {
        previousMaster = master ?? null;
        master = m;
        masterAt = Date.now();
        now = masterAt;
      },
      library: (answer) => {
        if (answer.type === "LibraryList") found = answer.found;
        else if (answer.type === "Manufacturers") manufacturers = answer.names;
        else opened = answer.fixture_type;
      },
    },
    ownDeviceId(),
  );

  // @req FR-076
  const countdown = $derived(master ? countdownText(master, now - masterAt) : null);
  // @req FR-074
  const lostRole = $derived(master ? masterView(master, previousMaster).notice : null);
  $effect(() => {
    if (master?.fallback_in_ms === null || master === undefined) return;
    const timer = setInterval(() => (now = Date.now()), 250);
    return () => clearInterval(timer);
  });
  // @req FR-092
  $effect(() => {
    void screen.update(master?.master === true, visible);
  });
  const send = (m: Parameters<typeof connection.send>[0]) => connection.send(m);

  const FOLLOWED = "dmx-studio-network-trial";

  /**
   * Opens the user interface under the new address of a change this device
   * has not followed yet, if the new web port answers (FR-045); otherwise
   * the Settings screen shows the countdown to the old settings (FR-046).
   */
  // @req FR-045, FR-046
  async function follow(status: NetworkStatus) {
    let followed: number | null = null;
    try {
      const kept = window.sessionStorage.getItem(FOLLOWED);
      followed = kept === null ? null : Number(kept);
      if (status.trial) window.sessionStorage.setItem(FOLLOWED, String(status.trial.id));
    } catch {
      // Without storage the device follows every change it sees once per page.
    }
    const target = followTarget(status, window.location, followed);
    if (target === null) {
      if (status.trial === null) newPortUnreachable = false;
      return;
    }
    if (String(status.settings.web_port) === window.location.port) {
      window.location.reload();
      return;
    }
    try {
      const timeout = new AbortController();
      const timer = setTimeout(() => timeout.abort(), 3000);
      await fetch(target, { mode: "no-cors", cache: "no-store", signal: timeout.signal });
      clearTimeout(timer);
      window.location.assign(target);
    } catch {
      newPortUnreachable = true;
    }
  }

  // MIDI controllers act on every screen (ADR-0078); a device that used MIDI
  // before opens it again at once (FR-033).
  let midiVersion = $state(0);
  const midi = new MidiRouter(send, () => midiVersion++);
  $effect(() => {
    if (show) midi.update(show, selection);
  });
  try {
    void resumeMidi(
      window.localStorage,
      navigator as Navigator & { requestMIDIAccess?: () => Promise<unknown> },
      midi,
    );
  } catch {
    // Without storage MIDI starts from Settings.
  }

  // What is shown: a screen of the wide navigation, or on the phone a tab or
  // a view opened from More, drawn in the wide layout (FR-511).
  let wideView: View = $state("Live");
  let phoneTab = $state<PhoneTab>("Live");
  let phoneItem: MoreItem | undefined = $state();
  const phoneMore: View | undefined = $derived(phoneItem && moreTarget(phoneItem).view);
  let showMenu = $state(false);
  /** The height of the masters bar on the phone, for the sheets above it (FR-503). */
  let mastersHeight = $state(0);
  let section: string | undefined = $state();
  /** Counts the calls of `open`, so that the same section can be chosen again (FR-526). */
  let navigation = $state(0);

  // @req FR-500, FR-501
  const layout = $derived(layoutFor(width));
  setContext<WindowLayout>(WINDOW_LAYOUT, () => layout);
  const view: View = $derived(
    layout === "wide" ? wideView : (phoneMore ?? (phoneTab === "More" ? "Live" : phoneTab)),
  );
  /** The list of More, a page of its own on the phone (board Phone). */
  const morePage = $derived(layout === "phone" && phoneTab === "More" && phoneMore === undefined);
  const phoneHead = $derived(
    phoneHeader(phoneTab, $phoneSubtitle, show?.project, phoneItem, section),
  );
  // @req FR-503, FR-552, FR-553, NFR-012
  const placed = $derived(frame(width, height, view));
  // Some views of More have a phone layout of their own.
  const forcedWide = $derived(layout === "phone" && drawnWide(phoneMore));
  /** Setup and Effects are drawn edge to edge in the wide layout: their panels reach the top bar. */
  const flush = $derived(layout === "wide" && (view === "Setup" || view === "Effects"));
  /** The phone's own screens fill the page themselves (board Phone). */
  const phoned = $derived(layout === "phone" && !forcedWide);
  const Screen = $derived(SCREENS[view]);

  const ctx: ScreenContext | undefined = $derived(
    show
      ? {
          show,
          send,
          layout: forcedWide ? "wide" : layout,
          width: forcedWide ? Math.max(width, 1024) : width,
          height,
          // @req FR-502
          panels: panelMode(forcedWide ? Math.max(width, 1024) : width),
          selection,
          select: (ids: number[]) => (selection = ids),
          projects,
          library: { found, manufacturers, opened },
          section,
          navigation,
          consumeSection: () => (section = undefined),
          open,
          master: { status: master, previous: previousMaster },
          flow: flowReport,
          channels: channelsReport,
          effectPreview,
          effectMoved,
          effectLibrary,
          nodes,
          traffic,
          network: { status: network, at: networkAt, unreachable: newPortUnreachable },
          connected: status === "connected",
          midi: { router: midi, version: midiVersion },
        }
      : undefined,
  );

  const statusText = $derived(
    status === "connected"
      ? "Connected"
      : status === "outdated"
        ? "Connection lost, reconnecting…"
        : "Connecting…",
  );

  /** Opens a view in the current layout; on the phone views without a tab open as from More. */
  function open(next: View, at?: string) {
    section = at;
    navigation += 1;
    showMenu = false;
    if (layout === "wide") {
      wideView = next;
    } else if (next === "Live" || next === "Channels" || next === "Setup") {
      phoneItem = undefined;
      phoneTab = next;
    } else {
      phoneItem = next;
      phoneTab = "More";
    }
  }

  // @req FR-500
  function chooseTab(tab: PhoneTab) {
    phoneItem = undefined;
    section = undefined;
    phoneTab = tab;
  }

  // @req FR-511
  function chooseMore(item: MoreItem) {
    phoneItem = item;
    section = undefined;
  }

  // @req FR-1208
  function goBack() {
    if (phoneItem) ({ more: phoneItem, section } = phoneBack(phoneItem, section));
  }
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} />
<svelte:document onvisibilitychange={() => (visible = document.visibilityState === "visible")} />

<div
  class={["shell", `layout-${placed.layout}`, `tabs-${placed.tabs}`, `masters-${placed.masters}`]}
  style:--masters-h={placed.masters === "bar" && mastersHeight ? `${mastersHeight}px` : undefined}
>
  <!-- @req FR-011, FR-026, FR-028, FR-501, FR-526, FR-553 -->
  <header class="top">
    {#if layout === "phone"}
      <!-- @req FR-500, FR-553: the phone header of the board Phone: title, page or show, output state -->
      <div class="phonehead">
        {#if phoneMore}
          <!-- @req FR-1208 -->
          <button type="button" class="plain back" aria-label="Back" onclick={goBack}>‹</button>
        {/if}
        <strong>{phoneHead.title}</strong>
        <span class="phonesub">{phoneHead.subtitle}</span>
        <span class="grow"></span>
        {#if $phoneTempo}
          <!-- @req FR-914 -->
          <span class="phonetempo mono">
            {$phoneTempo.bpm} BPM
            <span
              class="beatmarks"
              role="img"
              aria-label={`Beat ${$phoneTempo.beat} of ${$phoneTempo.beats}`}
            >
              {#each { length: $phoneTempo.beats }, i (i)}
                <span class={["beatmark", { lit: $phoneTempo.beat === i + 1, first: i === 0 }]}
                ></span>
              {/each}
            </span>
          </span>
        {/if}
        <!-- @req FR-1417 -->
        <MasterMark master={master?.master === true} onopen={() => open("Settings", "Master")} />
        {#if show}
          <button
            type="button"
            class={["plain", "output", { off: !show.output_enabled }]}
            onclick={() => open(OUTPUT_TARGET.view, OUTPUT_TARGET.section)}
          >
            {phoneOutputText(show.output_enabled)}
          </button>
        {/if}
      </div>
    {:else}
      <div class="name">
        <svg
          class="logo"
          width="22"
          height="22"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          aria-hidden="true"
        >
          <circle cx="12" cy="12" r="4"></circle><path
            d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"
          ></path>
        </svg>
        {#if layout === "wide"}
          <!-- @req FR-526 -->
          <div class="showmenu">
            <!-- @req FR-1475 -->
            <button
              type="button"
              class="brand"
              aria-haspopup="menu"
              aria-expanded={showMenu}
              aria-label={`${show?.project ?? "Project"}, project menu`}
              title={`${show?.project ?? "Project"} · ${statusText}`}
              onclick={() => (showMenu = !showMenu)}
            >
              <strong class="title">dmx-studio</strong>
              <span class={["sub", status]} role="status">
                <span class="dot" aria-hidden="true"></span>
                <span class="subtext">{show?.project ?? "Project"} · {statusText}</span>
                <span aria-hidden="true">▾</span>
              </span>
            </button>
            {#if showMenu}
              <div class="dropdown" role="menu">
                {#each SHOW_MENU as item (item)}
                  <button type="button" role="menuitem" onclick={() => open(item)}>{item}</button>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
    {#if layout === "wide"}
      <!-- @req FR-501, NFR-057 -->
      <nav class="tabs nav" aria-label="Screens">
        {#each WIDE_SCREENS as s (s)}
          <button
            type="button"
            aria-current={wideView === s ? "page" : undefined}
            onclick={() => open(s)}
          >
            {s}
          </button>
        {/each}
      </nav>
      {#if show}
        <div class="state">
          <!-- @req FR-526, FR-553 -->
          <button
            type="button"
            class={["plain", "output", { off: !show.output_enabled }]}
            title={outputState(show)}
            aria-label={outputState(show)}
            onclick={() => open(OUTPUT_TARGET.view, OUTPUT_TARGET.section)}
          >
            {outputStateShort(show, width)}
          </button>
          <!-- @req FR-1416 -->
          <MasterMark master={master?.master === true} onopen={() => open("Settings", "Master")} />
          <span class="running" title="Running effects">▶ {runningCount(show)}</span>
          {#if placed.masters === "top"}
            <Masters {show} {send} place="top" />
          {/if}
        </div>
      {/if}
    {/if}
  </header>

  {#if show}
    {#each notices(show) as notice (notice.kind)}
      <p class={["notice", notice.kind]} role="status">{notice.text}</p>
    {/each}
    <Locate {show} {send} />
  {/if}

  {#if toast}
    <!-- @req FR-1409 -->
    <p class="toast" role="status">{toast}</p>
  {/if}

  {#if countdown}
    <!-- @req FR-076 -->
    <p class="notice countdown" role="alert">{countdown}</p>
  {/if}
  {#if lostRole}
    <!-- @req FR-074 -->
    <p class="notice lost" role="status">
      {lostRole}
      <button type="button" class="dismiss" onclick={() => (previousMaster = null)}>Dismiss</button>
    </p>
  {/if}

  {#if status === "outdated"}
    <p class="notice outdated" role="status">
      Connection to the server lost. The values shown may be outdated; reconnecting…
    </p>
  {/if}

  <div class="body">
    <main class={{ forced: forcedWide, flush, phoned }}>
      {#if error}
        <p class="error" role="alert">
          {error}
          <button type="button" class="dismiss" onclick={() => (error = "")}>Dismiss</button>
        </p>
      {/if}
      {#if !ctx}
        <p class="empty">Connecting to the server…</p>
      {:else}
        <!-- @req FR-511: a view opened from More is drawn wide; scroll sideways, zoom with two fingers -->
        <div class="content">
          {#if morePage}
            <!-- @req FR-511, FR-526: More is a page of its own on the phone -->
            <PhoneMore open={chooseMore} />
          {:else if layout === "phone" && !forcedWide && PHONE_SCREENS[view]}
            {const PhoneScreen = $derived(PHONE_SCREENS[view])}
            <PhoneScreen {ctx} />
          {:else}
            <Screen {ctx} />
          {/if}
        </div>
      {/if}
    </main>

    {#if layout === "phone"}
      {#if show}
        <!-- @req FR-503, FR-552 -->
        {#if placed.masters === "right"}
          <Masters {show} {send} place="right" />
        {:else}
          <!-- Measured: sheets end above the bar, however high touch makes it. -->
          <div bind:offsetHeight={mastersHeight}>
            <Masters {show} {send} place="bar" />
          </div>
        {/if}
      {/if}
      <!-- @req FR-500, FR-552, NFR-012, NFR-057 -->
      <nav class="tabs phonetabs" aria-label="Main">
        {#each PHONE_TABS as t (t)}
          <button
            type="button"
            aria-current={phoneTab === t ? "page" : undefined}
            onclick={() => chooseTab(t)}
          >
            <svg
              width="22"
              height="22"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <path d={PHONE_ICONS[t]}></path>
            </svg>
            {t}
          </button>
        {/each}
      </nav>
    {/if}
  </div>
</div>

<style>
  /* Shared tokens and base styles: app.css (ADR-0090).
     @req NFR-020: the 44 px touch areas of every control come from app.css. */
  .shell {
    height: 100vh;
    height: 100dvh;
    display: flex;
    flex-direction: column;
    --masters-h: calc(var(--live-h) + 16px);
  }
  /* Board Phone: tab bar 60 px, masters bar 8 + 48 + 8 px and a line. */
  .shell.layout-phone {
    --bar-h: 60px;
    --masters-h: 65px;
  }
  /* @req FR-503: sheets end above the masters bar and the tabs. */
  /* Drawers and their backdrop start below the top bar (board Tablet). */
  .shell.layout-wide {
    --sheet-top: var(--top-h);
  }
  .shell.layout-phone.tabs-bottom {
    --sheet-bottom: calc(var(--masters-h) + var(--bar-h));
  }
  .shell.layout-phone.tabs-rail {
    --sheet-left: var(--rail-w);
    /* The masters strip: 96 px, its padding and its line (Masters.svelte). */
    --sheet-right: calc(96px + 2 * var(--gap) + 1px);
  }
  .top {
    min-height: var(--top-h);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--pad);
    padding: 0 var(--pad);
    background: var(--surface);
    border-bottom: 1px solid var(--line);
  }
  .layout-phone .top {
    height: 52px;
    min-height: 0;
    padding: 0 12px;
    box-sizing: border-box;
  }
  .phonehead {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .phonehead .back {
    border: 0;
    background: transparent;
    width: 44px;
    height: 44px;
    margin-left: -12px;
    padding: 0;
    font-size: 26px;
  }
  .phonehead strong {
    font-size: 16px;
    font-weight: 700;
    white-space: nowrap;
  }
  .phonesub {
    min-width: 0;
    font-size: var(--fs-small);
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .grow {
    flex: 1;
  }
  .phonehead .output {
    padding: 0;
    font-size: 11px;
  }
  /* @req FR-500: the phone's screens bring their own padding and scrolling (board Phone). */
  main.phoned {
    padding: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  main.phoned .content {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  /* The name gives way to the navigation and the masters: long names end in an ellipsis. */
  .name {
    min-width: 180px;
    max-width: 320px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .layout-phone .name {
    min-width: 0;
  }
  .logo {
    flex-shrink: 0;
    color: var(--warn);
  }
  .brand {
    min-width: 0;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 0;
    padding: 0;
    background: transparent;
    border: 0;
    line-height: 1.15;
    text-align: left;
  }
  div.brand {
    display: flex;
  }
  button.brand {
    max-width: 100%;
    min-height: var(--live-h);
  }
  .title {
    font-weight: 700;
    font-size: 15px;
    white-space: nowrap;
  }
  .title,
  .subtext {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .subtext {
    min-width: 0;
  }
  .showmenu {
    position: relative;
    min-width: 0;
  }
  .dropdown {
    position: absolute;
    top: 100%;
    left: 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 10rem;
    padding: 4px;
    background: var(--surface-2);
    border: 1px solid var(--control-line);
    border-radius: var(--radius);
  }
  .dropdown button {
    justify-content: flex-start;
    border: 0;
    background: transparent;
  }
  .sub {
    min-width: 0;
    max-width: 100%;
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: var(--fs-small);
    font-weight: 400;
    color: var(--muted);
    white-space: nowrap;
  }
  .sub.connected .dot {
    color: var(--ok);
  }
  .sub.outdated {
    color: var(--danger);
  }
  .sub.connecting .dot {
    color: var(--warn);
  }
  .dot {
    flex-shrink: 0;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
  }
  .nav,
  .state {
    flex-shrink: 0;
  }
  .state {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: var(--gap);
  }
  /* The output state reads as the prototype's status text, but leads to Settings. */
  .output {
    min-height: var(--live-h);
    padding: 0 8px;
    background: transparent;
    border: 0;
    color: var(--muted);
    font-size: var(--fs-small);
    font-weight: 400;
    gap: 6px;
  }
  .output::before {
    content: "";
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: var(--ok);
  }
  .output.off {
    color: var(--danger);
  }
  .output.off::before {
    background: var(--danger);
  }
  .running {
    font-size: var(--fs-small);
    color: var(--muted);
    white-space: nowrap;
  }
  /* Tablet width: the top bar still holds the masters (board Tablet). */
  @media (max-width: 1279px) {
    .layout-wide .name {
      min-width: 0;
    }
    .layout-wide .nav button {
      padding: 0 12px;
    }
    .layout-wide .running {
      display: none;
    }
    .layout-wide .top {
      gap: 8px;
    }
  }
  .toast {
    position: fixed;
    left: 50%;
    bottom: calc(var(--bar-h) + 16px);
    z-index: 100;
    transform: translateX(-50%);
    margin: 0;
    padding: 6px 14px;
    background: var(--line-strong);
    border-radius: 6px;
    pointer-events: none;
  }
  .notice {
    flex-shrink: 0;
    margin: 0;
    padding: 8px var(--pad);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .notice.fallback,
  .notice.countdown {
    background: var(--warn);
    color: var(--warn-ink);
  }
  .notice.preparing,
  .notice.lost,
  .notice.grandmaster {
    background: var(--warn-bg);
    color: var(--warn-text);
  }
  .notice.blackout {
    background: var(--blackout-on);
    color: var(--white);
  }
  /* @req FR-1484 */
  .notice.output {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .notice.freeze {
    background: var(--accent-bg);
    color: var(--accent-bright);
  }
  .notice.outdated {
    background: var(--danger-bg);
    color: var(--danger);
  }

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  /* @req FR-552: sideways phone: rail on the left, masters strip on the right. */
  .tabs-rail .body {
    display: grid;
    grid-template-columns: var(--rail-w) minmax(0, 1fr) auto;
    grid-template-rows: minmax(0, 1fr);
  }
  .tabs-rail .body > main {
    grid-column: 2;
    grid-row: 1;
  }
  .tabs-rail .body > :global(.masters) {
    grid-column: 3;
    grid-row: 1;
  }
  .tabs-rail .body > nav {
    grid-column: 1;
    grid-row: 1;
  }
  main {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: auto;
    padding: var(--pad);
  }
  /* @req FR-511: the wide layout on a phone, scrolled sideways and zoomed by the browser. */
  /* The screens fill the work area: .content is as high as main, and taller screens scroll in main. */
  .content {
    box-sizing: border-box;
    height: 100%;
  }
  main.flush {
    padding: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  main.flush .content {
    flex: 1;
    min-height: 0;
  }
  main.forced .content {
    min-width: 1024px;
    touch-action: pan-x pan-y pinch-zoom;
  }
  .masters-bar :global(.masters),
  .masters-right :global(.masters) {
    position: relative;
    z-index: 12;
  }

  /* @req NFR-057: navigation keeps 44 px also with a mouse. */
  .tabs button {
    min-height: var(--live-h);
    min-width: var(--live-h);
  }
  .nav {
    display: flex;
    gap: 4px;
  }
  .nav button {
    padding: 0 18px;
    background: transparent;
    border: 0;
    border-radius: var(--radius);
    color: var(--muted);
    font-size: var(--fs);
    font-weight: 500;
  }
  .nav button[aria-current="page"] {
    background: var(--accent-bg);
    color: var(--text);
    font-weight: 600;
  }
  .phonetabs {
    position: relative;
    z-index: 12;
    flex-shrink: 0;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    height: var(--bar-h);
    background: var(--surface);
    border-top: 1px solid var(--line);
  }
  .tabs-rail .phonetabs {
    width: var(--rail-w);
    height: auto;
    grid-template-columns: 1fr;
    grid-auto-rows: var(--rail-w);
    align-content: start;
    border-top: 0;
    border-right: 1px solid var(--line);
  }
  .phonetabs button {
    height: 100%;
    flex-direction: column;
    gap: 3px;
    padding: 0 2px;
    background: transparent;
    border: 0;
    border-radius: 0;
    color: var(--muted);
    font-size: 11px;
    font-weight: 600;
  }
  .phonetabs button:hover:not(:disabled),
  .nav button:hover:not(:disabled) {
    color: var(--text);
    border-color: transparent;
  }
  /* The active tab is amber in the board, like the master values. */
  .phonetabs button[aria-current="page"] {
    color: var(--accent-text);
  }
  .error {
    margin-bottom: var(--pad);
  }
  .phonetempo {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }
  .beatmarks {
    display: flex;
    gap: 3px;
  }
  .beatmark {
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
  }
  .beatmark.lit {
    background: var(--accent);
  }
  .beatmark.lit.first {
    background: var(--warn);
  }
</style>
