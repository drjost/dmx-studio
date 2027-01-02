<script lang="ts">
  // The shell (ADR-0063): the wide layout from 1024 px with the screens in the
  // top bar, the phone layout below with shortcuts, menu and footer. Screens
  // are registered in `screens/index.ts`; their names live in `lib/shell.ts`.
  import { setContext } from "svelte";
  import MasterMark from "./components/MasterMark.svelte";
  import MessageBar from "./components/MessageBar.svelte";
  import { measured } from "./lib/measure";
  import { messages, states } from "./lib/messages.svelte";
  import type { State } from "./protocol/State";
  import type { FixtureType } from "./protocol/FixtureType";
  import type { Found } from "./protocol/Found";
  import { Connection, serverUrl, type ProjectList, type Status } from "./lib/connection";
  import { valueWatch } from "./lib/valuewatch";
  import Locate from "./Locate.svelte";
  import {
    ScreenKeeper,
    deviceId,
    masterView,
    randomDeviceId,
    secondsLeft,
    type MasterStatus,
    type WakeLock,
  } from "./lib/master";
  import Masters from "./Masters.svelte";
  import PhoneMore from "./phone/PhoneMore.svelte";
  import { PHONE_SCREENS } from "./phone";
  import { drawnWide, phoneBack, phoneHeader, phoneSubtitle } from "./lib/phone";
  import ScreenIcon from "./components/ScreenIcon.svelte";
  import PhoneLive from "./phone/PhoneLive.svelte";
  import { PhoneBar, controlNames, modes } from "./lib/phoneBar.svelte";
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
    type Screen as ScreenName,
    SHOW_MENU,
    WIDE_SCREENS,
    frame,
    layoutFor,
    moreTarget,
    outputState,
    outputStateShort,
    panelMode,
    runningCount,
    type MoreItem,
    type PhoneTab,
    type View,
  } from "./lib/shell";

  let show: State | undefined = $state();
  let status = $state<Status>("connecting");
  let projects: ProjectList | undefined = $state();
  let flowReport: FlowReport | undefined = $state();
  let channelsReport: ChannelsReport | undefined = $state();
  let effectPreview: EffectPreviewReport | undefined = $state();
  let effectMoved: { from: string; to: string | null } | undefined = $state();
  let effectLibrary: string[] | undefined = $state();
  let lastError: { message: string; at: number } | undefined = $state();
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
  /** Withdraws the hint about the lost master role. */
  let withdrawLost: (() => void) | undefined;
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
      // @req FR-1613
      error: (e) => {
        if (e) {
          lastError = { message: e, at: Date.now() };
          messages.error(e);
        }
      },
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
        // @req FR-074
        const lost = masterView(m, previousMaster).notice;
        if (lost) withdrawLost = messages.hint(lost);
        else if (m.master) withdrawLost?.();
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
  const fallbackSeconds = $derived(master ? secondsLeft(master, now - masterAt) : null);
  // @req FR-1616
  $effect(() => {
    messages.setStates(show ? states(show, status, fallbackSeconds, nodes) : []);
  });
  // @req FR-225
  const loadNotes = $derived(show?.load_messages?.join(" ") ?? "");
  $effect(() => {
    if (loadNotes) return messages.hint(loadNotes);
  });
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
  // @req FR-1633, FR-1634, FR-1635, FR-1636
  const shortcuts: ScreenName[] = ["Live", "Channels", "Setup", "Signal flow", "Effects"];
  let picker = $state(false);
  let pageIndex = $state(0);
  const bar = new PhoneBar();
  const unread = $derived(messages.unread);
  $effect(() => {
    if (layout !== "phone") return;
    const activity = () => bar.activity();
    activity();
    const events = ["pointerdown", "pointerup", "input", "keydown", "scroll"];
    for (const event of events) window.addEventListener(event, activity, true);
    return () => {
      clearTimeout(bar.timer);
      for (const event of events) window.removeEventListener(event, activity, true);
    };
  });
  let wideView: View = $state("Live");
  let phoneTab = $state<PhoneTab>("Live");
  let phoneItem: MoreItem | undefined = $state();
  const phoneMore: View | undefined = $derived(phoneItem && moreTarget(phoneItem).view);
  let showMenu = $state(false);
  /** The height of the masters bar on the phone, for the sheets above it (FR-503). */
  let mastersHeight = $state(0);
  /** The height of the message bar, above which panels and sheets end (FR-1613). */
  let messagesHeight = $state(0);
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
  let liveEditing = $state(false);
  const placed = $derived(frame(width, height, view, liveEditing));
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
          onLiveEdit: (editing) => (liveEditing = editing),
          open,
          master: { status: master, previous: previousMaster },
          flow: flowReport,
          channels: channelsReport,
          effectPreview,
          effectMoved,
          effectLibrary,
          lastError,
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
    picker = false;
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

  messages.navigate = open;

  // @req FR-500
  function chooseTab(tab: PhoneTab) {
    phoneItem = undefined;
    section = undefined;
    picker = false;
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
  style:--msg-h={`${messagesHeight}px`}
>
  <!-- @req FR-011, FR-026, FR-028, FR-501, FR-526, FR-553 -->
  <header class="top">
    {#if layout === "phone"}
      <!-- @req FR-1633, FR-1636 -->
      <nav class="phonehead" aria-label="Main">
        <button
          type="button"
          aria-label="Menu"
          title="Menu"
          aria-current={morePage ? "page" : undefined}
          onclick={() => chooseTab("More")}
        >
          <ScreenIcon name="Menu" />
        </button>
        {#each shortcuts as item (item)}
          {const active = $derived(!morePage && !forcedWide && view === item)}
          <button
            type="button"
            aria-current={active ? "page" : undefined}
            aria-label={item}
            title={item === "Live" && active ? $phoneSubtitle || item : item}
            aria-expanded={item === "Live" && active ? picker : undefined}
            onclick={() => {
              if (item === "Live" && active) picker = !picker;
              else open(item);
            }}
          >
            <ScreenIcon name={item} />{#if item === "Live"}<small aria-hidden="true">▾</small>{/if}
          </button>
        {/each}
        {#if master?.master}<span
            class="crown"
            role="img"
            aria-label="This device is the master device"
            title="This device is the master device"
          >
            ♛
          </span>{/if}
        <button
          type="button"
          data-history
          class={["bell", { unread }]}
          aria-label="Notifications"
          title="Notifications"
          aria-expanded={messages.historyOpen}
          onclick={() => messages.openHistory(!messages.historyOpen)}
        >
          <ScreenIcon name="Notifications" />
        </button>
      </nav>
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
            aria-label={s}
            title={s}
            aria-current={wideView === s ? "page" : undefined}
            onclick={() => open(s)}
          >
            <ScreenIcon name={s} /><span>{s}</span>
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
    <Locate {show} {send} />
  {/if}

  <div class="body">
    <main class={{ forced: forcedWide, flush, phoned }}>
      {#if !ctx}
        <p class="empty">Connecting to the server…</p>
      {:else}
        <!-- @req FR-511: a view opened from More is drawn wide; scroll sideways, zoom with two fingers -->
        {#if phoned && phoneMore}
          <div class="subhead">
            <button type="button" aria-label="Back" onclick={goBack}>‹</button>{phoneHead.title}
          </div>
        {/if}
        <div class="content">
          {#if morePage}
            <!-- @req FR-511, FR-526: More is a page of its own on the phone -->
            <PhoneMore open={chooseMore}>
              <Masters place="menu" show={ctx.show} {send} />
              <fieldset>
                <legend>Visible controls</legend>
                {#each controlNames as label, i (label)}
                  <label>
                    {label}<select
                      aria-label={label}
                      value={bar.settings[i]}
                      onchange={(e) =>
                        bar.change(i, modes[e.currentTarget.selectedIndex] ?? "Always")}
                    >
                      {#each modes as mode (mode)}<option value={mode}>
                          {mode}{mode === "Auto" ? " · 5 s" : ""}
                        </option>{/each}
                    </select>
                  </label>
                {/each}
              </fieldset>
            </PhoneMore>
          {:else if phoned && view === "Live"}
            <PhoneLive {ctx} bind:picker bind:page={pageIndex} />
          {:else if layout === "phone" && !forcedWide && PHONE_SCREENS[view]}
            {const PhoneScreen = $derived(PHONE_SCREENS[view])}
            <PhoneScreen {ctx} />
          {:else}
            <Screen {ctx} />
          {/if}
        </div>
      {/if}
    </main>

    <!-- @req FR-1613, FR-1619: above the masters bar on the phone, never covered. -->
    <div class="messages" {@attach measured((slot) => (messagesHeight = slot.offsetHeight))}>
      <MessageBar {layout} />
    </div>

    {#if layout === "phone"}
      {#if show}
        <!-- @req FR-503, FR-552 -->
        <div bind:offsetHeight={mastersHeight}>
          <Masters {show} {send} place="bar" {bar} />
        </div>
      {/if}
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
  .shell.layout-phone {
    --bar-h: 0px;
    --masters-h: 0px;
  }
  /* @req FR-503: sheets end above the masters bar and the tabs. */
  /* Drawers and their backdrop start below the top bar (board Tablet). */
  .shell.layout-wide {
    --sheet-top: var(--top-h);
    --sheet-bottom: var(--msg-h, 0px);
  }
  .shell.layout-phone {
    --sheet-bottom: calc(var(--masters-h) + var(--msg-h, 0px));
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
    padding: 0;
  }
  .phonehead {
    display: flex;
    width: 100%;
    align-items: center;
    overflow-x: auto;
  }
  .phonehead button {
    flex: 1;
    min-width: 44px;
    height: 44px;
    padding: 0;
    gap: 1px;
    background: transparent;
    border-color: transparent;
    color: var(--text);
  }
  .phonehead button[aria-current],
  .phonehead .bell[aria-expanded="true"] {
    background: var(--accent-bg);
    color: var(--accent-text);
    border-color: var(--accent-line);
  }
  .crown {
    font-size: 13px;
    width: 12px;
    color: var(--accent);
  }
  .bell {
    position: relative;
  }
  .bell.unread::after {
    content: "";
    position: absolute;
    left: calc(50% + 5px);
    top: 7px;
    background: var(--warn);
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .subhead,
  fieldset label {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  fieldset label {
    flex-direction: row;
    justify-content: space-between;
    margin: 4px 0;
  }
  fieldset {
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  fieldset select,
  .subhead button {
    min-height: 44px;
    min-width: 44px;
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
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  /* Above every overlay, also a modal one: nothing covers the messages. */
  .messages {
    position: relative;
    z-index: 220;
    flex-shrink: 0;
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
  .nav button:hover:not(:disabled) {
    color: var(--text);
  }
  .nav button {
    gap: 6px;
    padding: 0 10px;
  }
  @media (max-width: 1399px) {
    .masters-top .nav button span {
      display: none;
    }
  }
</style>
