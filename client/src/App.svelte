<script lang="ts">
  // The shell (ADR-0040): top bar with connection, Freeze and Blackout,
  // notices, four areas as tabs at the bottom or in a rail on the left.
  import type { State } from "./protocol/State";
  import type { Attribute } from "./protocol/Attribute";
  import { Connection, serverUrl, type Status } from "./lib/connection";
  import Settings from "./Settings.svelte";
  import ChannelView from "./ChannelView.svelte";
  import Scenes from "./Scenes.svelte";
  import Animations from "./Animations.svelte";
  import Groups from "./Groups.svelte";
  import GroupMixer from "./GroupMixer.svelte";
  import SignalFlow from "./SignalFlow.svelte";
  import type { FlowReport } from "./protocol/FlowReport";
  import { propertyMessage } from "./lib/mixing";
  import Palettes from "./Palettes.svelte";
  import ControlPages from "./ControlPages.svelte";
  import Projects from "./Projects.svelte";
  import PatchSheet from "./PatchSheet.svelte";
  import StagePlan from "./StagePlan.svelte";
  import Locate from "./Locate.svelte";
  import Library from "./Library.svelte";
  import MasterDevice from "./MasterDevice.svelte";
  import {
    ScreenKeeper,
    countdownText,
    deviceId,
    masterView,
    randomDeviceId,
    type MasterStatus,
    type WakeLock,
  } from "./lib/master";
  import type { FixtureKey } from "./protocol/FixtureKey";
  import type { FixtureType } from "./protocol/FixtureType";
  import type { Found } from "./protocol/Found";
  import { typeLabel } from "./lib/fixtures";
  import PositionPad from "./PositionPad.svelte";
  import type { ProjectList } from "./lib/connection";
  import { planAdd, type AddPlan } from "./lib/addresses";
  import { attributesOf, levelOf, toggle } from "./lib/show";
  import {
    AREAS,
    blackoutMessage,
    freezeMessage,
    grandMasterMessage,
    notices,
    tabPlacement,
    type Area,
  } from "./lib/shell";

  let show: State | undefined = $state();
  let error = $state("");
  let selection: number[] = $state([]);
  // Fixtures selected in the Patch area, in the order of selection (US-094).
  let patchSelection: number[] = $state([]);
  let patchSheetOpen = $state(false);
  let status = $state<Status>("connecting");
  let projects: ProjectList | undefined = $state();
  let flowReport: FlowReport | undefined = $state();
  let area: Area = $state("Play");
  let width = $state(360);
  let height = $state(640);

  // The master role of this device (US-031, ADR-0051).
  let master: MasterStatus | undefined = $state();
  let previousMaster: MasterStatus | null = $state(null);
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
      status: (s) => (status = s),
      projects: (p) => (projects = p),
      flow: (r) => (flowReport = r),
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

  let name = $state("");
  let universe = $state(1);
  let address = $state(1);

  // The fixture library sheet and its answers (ADR-0045).
  let libraryOpen = $state(false);
  let found: Found | undefined = $state();
  let manufacturers: string[] = $state([]);
  let opened: FixtureType | undefined = $state();
  /** The type and mode to add; `key` is set for a type of the library. */
  let chosen: { type: FixtureType; mode: string; key: FixtureKey | null } | undefined = $state();

  const fixtureType = $derived(chosen?.type);
  const attributes = $derived(show ? attributesOf(show, selection) : []);
  // Re-creates the settings sheet when the selection or its patch changes.
  const patchSelected = $derived(
    patchSelection.filter((id) => show?.fixtures.some((f) => f.id === id)),
  );
  const sheetKey = $derived(
    JSON.stringify(
      patchSelected.map((id) => {
        const f = show?.fixtures.find((x) => x.id === id);
        return f
          ? [f.id, f.name, f.mode, f.universe, f.address, f.invert_pan, f.invert_tilt, f.swap]
          : [id];
      }),
    ),
  );
  // @req NFR-012
  const placement = $derived(tabPlacement(width, height));

  const statusText = $derived(
    status === "connected"
      ? "Connected"
      : status === "outdated"
        ? "Connection lost, reconnecting …"
        : "Connecting …",
  );

  // An add that overlaps other fixtures and waits for the operator (FR-002).
  let pending: { plan: AddPlan; count: number } | undefined = $state();

  // @req FR-002, FR-003
  function add(event: SubmitEvent) {
    event.preventDefault();
    const mode = fixtureType?.modes.find((m) => m.name === chosen?.mode);
    if (!show || !fixtureType || !mode) return;
    error = "";
    const count = mode.channels.length;
    const plan = planAdd(
      show,
      { name: name || fixtureType.name, typeName: fixtureType.name, mode: mode.name, count },
      universe,
      address,
    );
    // @req FR-176
    if (plan.message?.type === "AddFixture" && chosen?.key) {
      plan.message = { ...plan.message, key: chosen.key };
    }
    if (plan.error) {
      error = plan.error;
    } else if (plan.overlaps.length > 0) {
      pending = { plan, count };
    } else {
      sendAdd(plan, count);
    }
  }

  function sendAdd(plan: AddPlan, count: number) {
    if (plan.message) connection.send(plan.message);
    address += count;
    name = "";
    pending = undefined;
  }

  function set(attribute: Attribute, event: Event) {
    const level = Number((event.target as HTMLInputElement).value);
    // @req FR-535
    connection.send(propertyMessage(selection, attribute, level));
  }

  const send = (m: Parameters<typeof connection.send>[0]) => connection.send(m);

  // @req FR-202
  function setGrandMaster(event: Event) {
    send(grandMasterMessage(Number((event.target as HTMLInputElement).value)));
  }
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} />
<svelte:document onvisibilitychange={() => (visible = document.visibilityState === "visible")} />

<div class={["shell", placement]}>
  <!-- @req FR-026, FR-028, FR-011 -->
  <header class="top">
    <div class="name">
      <span class="title">dmx-studio</span>
      <span class={["status", status]} role="status">
        <span class="dot" aria-hidden="true"></span>{statusText}
      </span>
    </div>
    {#if show}
      <div class="safety">
        <!-- @req FR-202, FR-203 -->
        <label class={["master", { lowered: show.grand_master < 100 }]}>
          <span>GM {Math.round(show.grand_master)} %</span>
          <input
            type="range"
            min="0"
            max="100"
            step="1"
            value={show.grand_master}
            aria-label="Grand master"
            oninput={setGrandMaster}
          />
        </label>
        <button
          type="button"
          class={["freeze", { on: show.frozen }]}
          aria-pressed={show.frozen}
          onclick={() => send(freezeMessage(show!))}
        >
          Freeze
        </button>
        <button
          type="button"
          class={["blackout", { on: show.blackout }]}
          aria-pressed={show.blackout}
          onclick={() => send(blackoutMessage(show!))}
        >
          Blackout
        </button>
      </div>
    {/if}
  </header>

  {#if show}
    {#each notices(show) as notice (notice.kind)}
      <p class={["notice", notice.kind]} role="status">{notice.text}</p>
    {/each}
  {/if}

  {#if countdown}
    <!-- @req FR-076 -->
    <p class="notice countdown" role="alert">{countdown}</p>
  {/if}
  {#if lostRole}
    <!-- @req FR-074 -->
    <p class="notice lost" role="status">
      {lostRole}
      <button type="button" class="dismiss" onclick={() => (previousMaster = null)}>OK</button>
    </p>
  {/if}

  {#if show}
    <Locate {show} {send} />
  {/if}

  {#if status === "outdated"}
    <p class="notice outdated" role="status">
      Connection to the server lost. The values shown may be outdated; reconnecting …
    </p>
  {/if}

  <div class="body">
    <main>
      {#if error}
        <p class="error" role="alert">
          {error}
          <button type="button" class="dismiss" onclick={() => (error = "")}>OK</button>
        </p>
      {/if}

      {#if !show}
        <p class="empty">Connecting to the server …</p>
      {:else if area === "Play"}
        <ControlPages {show} {selection} {send} {width} {height} />
      {:else if area === "Programme"}
        <ul class="stats" aria-label="Overview">
          <li>
            <span class="value">{show.fixtures.length}</span><span class="key">Fixtures</span>
          </li>
          <li><span class="value">{selection.length}</span><span class="key">Selected</span></li>
          <li><span class="value">{show.scenes.length}</span><span class="key">Scenes</span></li>
        </ul>
        <section>
          <h2>Select fixtures</h2>
          {#if show.fixtures.length === 0}
            <p class="empty">No fixtures yet. Add them under Patch.</p>
          {:else}
            <ul class="list fixtures">
              {#each show.fixtures as f (f.id)}
                <li class={{ selected: selection.includes(f.id) }}>
                  <label>
                    <input
                      type="checkbox"
                      checked={selection.includes(f.id)}
                      onchange={() => (selection = toggle(selection, f.id))}
                    />
                    <span class="grow">{f.name}</span>
                    <span class="meta">{f.type_name} · U{f.universe}.{f.address}</span>
                  </label>
                </li>
              {/each}
            </ul>
          {/if}
        </section>

        {#if attributes.length > 0}
          <section>
            <div class="heading">
              <h2>Selected fixtures</h2>
              <!-- @req FR-214 -->
              <button type="button" onclick={() => send({ type: "Locate", fixtures: selection })}>
                Locate
              </button>
              <!-- @req FR-339, FR-535 -->
              {#if (show.by_hand ?? []).some((h) => selection.includes(h.fixture))}
                <button
                  type="button"
                  title="Release the values set by hand on the selected fixtures"
                  onclick={() => send({ type: "ReleaseByHand", fixtures: selection })}
                >
                  Release by hand
                </button>
              {/if}
            </div>
            <div class="list">
              {#each attributes as attribute (attribute)}
                <label class="fader">
                  <span>{attribute}</span>
                  <input
                    type="range"
                    min="0"
                    max="100"
                    step="1"
                    value={levelOf(show, selection, attribute)}
                    oninput={(e) => set(attribute, e)}
                  />
                  <output>{Math.round(levelOf(show, selection, attribute))} %</output>
                </label>
              {/each}
            </div>
          </section>
        {/if}
        <!-- @req FR-051, FR-052, FR-055, FR-056 -->
        <Groups {show} {selection} {send} select={(ids) => (selection = ids)} />
        <!-- @req FR-356, FR-366, FR-367, FR-370, FR-379, FR-541 -->
        <GroupMixer {show} {send} />
        <!-- @req FR-374, FR-375, FR-376, FR-377, FR-378 -->
        <SignalFlow {show} {send} report={flowReport} connected={status === "connected"} />
        <!-- @req FR-057, FR-058, FR-063 -->
        <Palettes {show} {selection} {send} />
        <!-- @req FR-036, FR-038 -->
        <PositionPad {show} {selection} {send} />
        <Scenes {show} {selection} {send} />
        <!-- @req FR-016, FR-017, FR-019, FR-020, FR-043, FR-053, FR-106, FR-114, FR-115 -->
        <Animations {show} {selection} {send} />
        <!-- @req FR-034, FR-035 -->
        <StagePlan {show} {send} />
      {:else if area === "Patch"}
        <ul class="stats" aria-label="Overview">
          <li>
            <span class="value">{show.fixtures.length}</span><span class="key">Fixtures</span>
          </li>
          <li>
            <span class="value">{new Set(show.fixtures.map((f) => f.universe)).size}</span>
            <span class="key">Universes</span>
          </li>
          <li>
            <span class="value">{show.fixture_types.length}</span><span class="key">Types</span>
          </li>
        </ul>
        <section>
          <h2>Add fixture</h2>
          <form onsubmit={add}>
            <!-- @req FR-171, FR-172, FR-174 -->
            <label class="wide">
              Type
              <button type="button" onclick={() => (libraryOpen = true)}>
                {chosen
                  ? `${typeLabel(chosen.type, [chosen.type])} · ${chosen.mode}`
                  : "Choose from library …"}
              </button>
            </label>
            <label class="wide">
              Name <input bind:value={name} placeholder={chosen?.type.name || "name"} />
            </label>
            <label class="number">
              Universe <input type="number" min="1" bind:value={universe} required />
            </label>
            <label class="number">
              Address <input type="number" min="1" max="512" bind:value={address} required />
            </label>
            <button type="submit" class="primary" disabled={!fixtureType}>Add</button>
          </form>
          {#if libraryOpen}
            <Library
              {show}
              {send}
              {found}
              {manufacturers}
              {opened}
              onchoose={(type, mode, key) => {
                chosen = { type, mode, key };
                libraryOpen = false;
              }}
              onclose={() => (libraryOpen = false)}
            />
          {/if}
          {#if pending}
            <!-- @req FR-002 -->
            <div class="callout" role="alertdialog" aria-labelledby="overlap-title">
              <strong id="overlap-title">Addresses already in use</strong>
              <p>
                Universe {universe}, address {address} overlaps {pending.plan.overlaps.join(", ")}.
                Both would react to the same channels.
              </p>
              <div class="actions">
                <button type="button" onclick={() => (pending = undefined)}>Cancel</button>
                <button
                  type="button"
                  class="primary"
                  onclick={() => sendAdd(pending!.plan, pending!.count)}
                >
                  Add anyway
                </button>
              </div>
            </div>
          {/if}
        </section>
        <section>
          <div class="heading">
            <h2>Fixtures</h2>
            {#if patchSelected.length > 0}
              <div class="actions">
                <span class="hint">{patchSelected.length} selected</span>
                <button type="button" onclick={() => (patchSelection = [])}>Clear</button>
                <button type="button" class="primary" onclick={() => (patchSheetOpen = true)}>
                  Settings
                </button>
              </div>
            {/if}
          </div>
          {#if show.fixtures.length === 0}
            <p class="empty">No fixtures yet.</p>
          {:else}
            <!-- @req US-094, FR-219 -->
            <ul class="list fixtures">
              {#each show.fixtures as f (f.id)}
                <li class={{ selected: patchSelection.includes(f.id) }}>
                  <label>
                    <input
                      type="checkbox"
                      checked={patchSelection.includes(f.id)}
                      onchange={() => (patchSelection = toggle(patchSelection, f.id))}
                    />
                    <span class="grow">{f.name}</span>
                    <span class="meta">
                      {f.type_name} · {f.mode} · U{f.universe}.{f.address}
                    </span>
                  </label>
                  {#if f.channels.includes("Pan") || f.channels.includes("Tilt")}
                    <!-- @req FR-037 -->
                    {#each [["invert_pan", "Invert pan"], ["invert_tilt", "Invert tilt"], ["swap", "Swap"]] as const as [field, label] (field)}
                      <button
                        type="button"
                        class={["switch", { off: !f[field] }]}
                        aria-pressed={f[field]}
                        aria-label={`${label} of ${f.name}`}
                        onclick={() =>
                          send({
                            type: "SetOrientation",
                            fixture: f.id,
                            invert_pan: f.invert_pan,
                            invert_tilt: f.invert_tilt,
                            swap: f.swap,
                            [field]: !f[field],
                          })}
                      >
                        {label}
                      </button>
                    {/each}
                  {/if}
                  <!-- @req FR-214 -->
                  <button
                    type="button"
                    aria-label={`Locate ${f.name}`}
                    onclick={() => send({ type: "Locate", fixtures: [f.id] })}
                  >
                    Locate
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </section>
        {#if patchSheetOpen && patchSelected.length > 0}
          {#key sheetKey}
            <PatchSheet
              {show}
              selection={patchSelected}
              {send}
              close={() => (patchSheetOpen = false)}
            />
          {/key}
        {/if}
      {:else}
        <ul class="stats" aria-label="Overview">
          <li>
            <span class={["value", show.output_enabled ? "on" : "off"]}>
              {show.output_enabled ? "On" : "Off"}
            </span>
            <span class="key">DMX output</span>
          </li>
          <li>
            <span class="value">{show.universes.filter((u) => u.route !== null).length}</span>
            <span class="key">Universes sent</span>
          </li>
          <li>
            <span class="value">{projects?.projects.length ?? "–"}</span>
            <span class="key">Projects</span>
          </li>
        </ul>
        <section>
          <div class="heading">
            <h2>Output</h2>
            <!-- @req FR-136 -->
            <button
              type="button"
              class={["switch", { off: !show.output_enabled }]}
              aria-pressed={show.output_enabled}
              onclick={() => send({ type: "SetOutputEnabled", enabled: !show!.output_enabled })}
            >
              DMX output {show.output_enabled ? "on" : "off"}
            </button>
          </div>
        </section>
        <!-- @req FR-073, FR-074, FR-078, FR-081 -->
        <MasterDevice {show} {send} status={master} previous={previousMaster} />
        <Settings {show} {send} />
        <Projects {show} {projects} {send} />
        <ChannelView {show} {send} />
      {/if}
    </main>

    <!-- @req NFR-012 -->
    <nav aria-label="Main">
      {#each AREAS as a (a)}
        <button
          type="button"
          aria-current={area === a ? "page" : undefined}
          onclick={() => (area = a)}
        >
          <span class="icon" aria-hidden="true">
            {#if a === "Play"}▮▮▮{:else if a === "Programme"}◆{:else if a === "Patch"}⊞{:else}⚙{/if}
          </span>
          {a}
        </button>
      {/each}
    </nav>
  </div>
</div>

<style>
  /* Shared tokens and base styles: app.css (ADR-0042).
     @req NFR-020: the 44 px touch areas of every control come from app.css. */
  .shell {
    height: 100vh;
    height: 100dvh;
    display: flex;
    flex-direction: column;
  }
  .top {
    height: var(--top-h);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
    padding: 0 var(--gap) 0 var(--pad);
    background: var(--surface);
    border-bottom: 1px solid var(--line);
  }
  .name {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .title {
    font-weight: 700;
    font-size: 14px;
    white-space: nowrap;
  }
  .status {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: var(--fs-small);
    color: var(--accent);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .status.connected {
    color: var(--ok);
  }
  .status.outdated {
    color: var(--danger);
  }
  .dot {
    flex-shrink: 0;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
  }
  .safety {
    display: flex;
    gap: var(--gap);
  }
  /* Freeze and Blackout carry the amber accent (ADR-0042). */
  .safety button {
    font-weight: 600;
    border-color: var(--accent);
    color: var(--accent);
    background: transparent;
  }
  .safety button.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .master {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    font-size: var(--fs-label);
    font-weight: 600;
    color: var(--label);
  }
  .master input {
    width: 88px;
  }
  .master.lowered {
    color: var(--accent);
  }
  .notice {
    flex-shrink: 0;
    margin: 0;
    padding: 5px var(--pad);
    font-size: var(--fs-small);
    font-weight: 600;
  }
  .notice.fallback,
  .notice.countdown {
    background: #ffb347;
    color: #1f1200;
  }
  .notice.preparing,
  .notice.lost {
    background: var(--accent-bg);
    color: var(--accent);
  }
  .notice.blackout {
    background: #ff6b6b;
    color: #1a0505;
  }
  .notice.output {
    background: var(--line-strong);
    color: #fff;
  }
  .notice.freeze {
    background: #5ea8ff;
    color: #04101f;
  }
  .notice.grandmaster {
    background: var(--accent-bg);
    color: var(--accent);
  }
  .notice.outdated {
    background: var(--accent);
    color: var(--accent-ink);
  }

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .rail .body {
    flex-direction: row-reverse;
  }
  main {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: var(--pad);
  }
  nav {
    flex-shrink: 0;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    height: var(--bar-h);
    background: var(--surface);
    border-top: 1px solid var(--line);
  }
  .rail nav {
    width: var(--rail-w);
    height: auto;
    grid-template-columns: 1fr;
    grid-auto-rows: var(--rail-w);
    align-content: start;
    border-top: 0;
    border-right: 1px solid var(--line);
  }
  nav button {
    height: 100%;
    flex-direction: column;
    gap: 3px;
    padding: 0 2px;
    background: transparent;
    border: 0;
    border-radius: 0;
    color: var(--muted);
    font-size: 10px;
    font-weight: 600;
  }
  nav button:hover:not(:disabled) {
    color: var(--text);
  }
  nav button[aria-current="page"] {
    color: var(--accent);
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .rail nav button[aria-current="page"] {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .icon {
    font-size: 15px;
    line-height: 1;
  }

  .stats .on {
    color: var(--ok);
  }
  .stats .off {
    color: var(--danger);
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--pad);
  }
  .heading h2 {
    margin: 0;
  }
  .switch {
    font-weight: 600;
    background: var(--ok-bg);
    border-color: var(--ok-line);
    color: var(--ok);
  }
  .switch.off {
    background: var(--line-strong);
    border-color: var(--muted);
    color: #fff;
  }
  .wide {
    flex: 1 1 9rem;
  }
  .number input {
    width: 5.5rem;
  }
  .fixtures label {
    flex: 1;
    min-width: 0;
    min-height: var(--row-h);
    flex-direction: row;
    align-items: center;
    gap: 8px;
    font-size: var(--fs);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
    cursor: pointer;
  }
  .fixtures li.selected {
    background: var(--accent-bg);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .fader {
    min-height: var(--row-h);
    flex-direction: row;
    align-items: center;
    gap: var(--pad);
    padding: 0 10px;
    border-top: 1px solid var(--line);
    font-size: var(--fs);
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
  }
  .fader:first-child {
    border-top: 0;
  }
  .fader span {
    width: 5.5rem;
  }
  .fader input {
    flex: 1;
  }
  .fader output {
    width: 3rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .error {
    margin-bottom: var(--pad);
  }
</style>
