<script lang="ts">
  // The Map step with its curve editor (FR-827, Map.dc.html): the curve on a
  // square plane, presets, the line between points, the points table and a
  // test input that moves or stands still.
  import Dialog from "./Dialog.svelte";
  import {
    MAP_MODES,
    MAP_PRESETS,
    addMiddlePoint,
    insertPoint,
    mapCurve,
    modeOf,
    movePoint,
    patchStep,
    pointsOf,
    removePoint,
    setFixed,
    setSource,
    setWrite,
    sourceOptions,
    lanesAt,
    typeText,
    range,
    freeName,
    type MapMode,
    type Point,
  } from "../lib/effects";
  import type { EffectDefinition } from "../protocol/EffectDefinition";

  let {
    definition,
    place,
    save,
    close,
  }: {
    definition: EffectDefinition;
    place: number;
    save: (next: EffectDefinition) => void;
    close: () => void;
  } = $props();

  const step = $derived(definition.steps![place]!);
  const stored = $derived(pointsOf(step));
  // While a point is dragged the curve follows at once; it is saved on release.
  let dragged: Point[] | undefined = $state();
  let drag = $state(-1);
  const points = $derived(dragged ?? stored);
  const mode = $derived(modeOf(step));

  const write = $derived(step.writes[0]!);
  const inLane = $derived(step.settings?.in?.lane);
  const inKind = $derived(lanesAt(definition, place).find((l) => l.name === inLane)?.kind);
  const outKind = $derived(
    lanesAt(definition, place + 1).find((l) => l.name === write.lane)?.kind ?? inKind,
  );
  const top = $derived(outKind ? range(outKind)[1] : 1);
  const outText = (y: number) => (top > 1 ? String(Math.round(y * top)) : y.toFixed(2));

  // @req NFR-051
  const reduced =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false;
  let moving = $state(!reduced);
  let still = $state(0.5);
  let t = $state(0);
  $effect(() => {
    if (!moving) return;
    let id = 0;
    const loop = (ms: number) => {
      t = ms / 1000;
      id = requestAnimationFrame(loop);
    };
    id = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(id);
  });
  const testIn = $derived(moving ? 0.5 + 0.5 * Math.sin(t * 1.3) : still);
  const testOut = $derived(mapCurve(points, mode, testIn));

  const X = (x: number) => 52 + x * 300;
  const Y = (y: number) => 12 + (1 - y) * 300;
  const curve = $derived.by(() => {
    let path = "";
    for (let j = 0; j <= 150; j++) {
      const x = j / 150;
      path += `${j ? " L" : "M"}${X(x).toFixed(1)} ${Y(mapCurve(points, mode, x)).toFixed(1)}`;
    }
    return path;
  });

  const put = (next: Point[]) => save(patchStep(definition, place, { points: next }));
  const putMode = (next: MapMode, base = definition) =>
    save(setFixed(base, place, "mode", MAP_MODES.indexOf(next)));

  function plane(event: PointerEvent | MouseEvent): Point {
    const box = (event.currentTarget as Element).closest("svg")!.getBoundingClientRect();
    const sx = ((event.clientX - box.left) / box.width) * 372;
    const sy = ((event.clientY - box.top) / box.height) * 372;
    return [(sx - 52) / 300, 1 - (sy - 12) / 300];
  }
  function move(event: PointerEvent) {
    if (drag < 0) return;
    const [x, y] = plane(event);
    dragged = movePoint(points, drag, x, y);
  }
  function up() {
    if (drag >= 0 && dragged) put(dragged);
    drag = -1;
  }
  $effect(() => {
    // The saved points have arrived.
    void stored;
    dragged = undefined;
  });
  function add(event: MouseEvent) {
    const [x, y] = plane(event);
    if (x > 0 && x < 1) put(insertPoint(points, x, y));
  }

  function chooseWrite(value: string) {
    if (value === "+new") {
      const taken = lanesAt(definition, definition.steps!.length).map((l) => l.name);
      save(setWrite(definition, place, 0, freeName(taken, "Level"), true));
    } else if (value !== (write.new ? "" : write.lane)) {
      save(setWrite(definition, place, 0, value, false));
    }
  }
</script>

<!-- @req FR-827 -->
<Dialog title="Map · input to output with a curve" width={1000} {close}>
  <p class="intro">
    Drag a point to change the curve · press twice on the plane to add a point, on a point to remove
    it · the end points move only up and down.
  </p>
  <div class="map">
    <div class="plane">
      <svg
        width="372"
        height="372"
        viewBox="0 0 372 372"
        role="application"
        aria-label="Curve from input to output"
        onpointermove={move}
        onpointerup={up}
        onpointerleave={up}
        ondblclick={add}
      >
        <rect
          x="52"
          y="12"
          width="300"
          height="300"
          rx="6"
          style="fill: var(--bg); stroke: var(--line)"
        ></rect>
        <path
          d="M127 12 V312 M202 12 V312 M277 12 V312 M52 87 H352 M52 162 H352 M52 237 H352"
          style="stroke: var(--line-soft)"
          stroke-width="1"
        ></path>
        <path
          d="M52 312 L352 12"
          style="stroke: var(--line)"
          stroke-width="1"
          stroke-dasharray="4 4"
        ></path>
        <path
          d={`M${X(testIn).toFixed(1)} 312 V${Y(testOut).toFixed(1)} H52`}
          style="stroke: var(--muted)"
          stroke-width="1"
          stroke-dasharray="3 3"
          fill="none"
          opacity="0.8"
        ></path>
        <path
          class="curve"
          d={curve}
          fill="none"
          style="stroke: var(--accent-text)"
          stroke-width="2.5"
        ></path>
        {#each points as p, i (i)}
          <circle
            cx={X(p[0])}
            cy={Y(p[1])}
            r={drag === i ? 9 : 7}
            style:fill={drag === i ? "var(--accent-text)" : "var(--surface-2)"}
            style="stroke: var(--accent-text)"
            stroke-width="2"
            role="button"
            tabindex="-1"
            aria-label={`Point ${i + 1}`}
            onpointerdown={(e) => {
              e.preventDefault();
              drag = i;
            }}
            ondblclick={(e) => {
              e.stopPropagation();
              put(removePoint(points, i));
            }}
          ></circle>
        {/each}
        <circle class="dot" cx={X(testIn)} cy={Y(testOut)} r="6" style="fill: var(--accent-bright)"
        ></circle>
        <text x="52" y="332">0</text>
        <text x="352" y="332" text-anchor="end">1</text>
        <text class="axis" x="202" y="352" text-anchor="middle">
          In · {inLane ?? "fixed value"}{inKind ? ` (${typeText(inKind)})` : ""}
        </text>
        <text x="44" y="316" text-anchor="end">0</text>
        <text x="44" y="20" text-anchor="end">{top}</text>
        <text class="axis" x="16" y="162" text-anchor="middle" transform="rotate(-90 16 162)">
          Out · {write.lane ?? "unset"}{outKind ? ` (${typeText(outKind)})` : ""}
        </text>
      </svg>
      <div class="readout mono">
        <span>in <em>{testIn.toFixed(2)}</em></span>
        <span>out <em>{outText(testOut)}</em></span>
      </div>
    </div>

    <div class="side">
      <div class="head">
        <b class="fx-grow">{place + 1} · Map</b>
        <label class="pick">
          In
          <select
            class="fx-field"
            value={inLane ?? ""}
            onchange={(e) =>
              save(setSource(definition, place, "in", e.currentTarget.value || null))}
          >
            <option value="">fixed value</option>
            {#each sourceOptions(definition, place, "in") as o (o.lane)}
              <option value={o.lane}>← {o.lane}</option>
            {/each}
          </select>
        </label>
        <label class="pick">
          writes
          <select
            class="fx-field writes"
            value={write.new ? "" : (write.lane ?? "")}
            onchange={(e) => chooseWrite(e.currentTarget.value)}
          >
            {#if write.new}
              <option value="">+ {write.lane}{outKind ? ` · ${typeText(outKind)}` : ""}</option>
            {:else}
              <option value="+new">+ new lane</option>
            {/if}
            {#each lanesAt(definition, place) as lane (lane.name)}
              <option value={lane.name}>{lane.name}</option>
            {/each}
          </select>
        </label>
      </div>
      <div>
        <div class="fx-lb">Presets</div>
        <div class="fx-row">
          {#each MAP_PRESETS as preset (preset.label)}
            <button
              type="button"
              class="fx-sb solid"
              onclick={() =>
                putMode(preset.mode, patchStep(definition, place, { points: preset.points }))}
            >
              {preset.label}
            </button>
          {/each}
        </div>
      </div>
      <div>
        <div class="fx-lb">Between points</div>
        <div class="fx-row">
          {#each MAP_MODES as m (m)}
            <button
              type="button"
              class={["fx-sb", "solid", { on: mode === m }]}
              aria-pressed={mode === m}
              onclick={() => putMode(m)}
            >
              {m}
            </button>
          {/each}
        </div>
      </div>
      <div>
        <div class="fx-lb">Points · in → out</div>
        <div class="points">
          {#each points as p, i (i)}
            {const end = $derived(i === 0 || i === points.length - 1)}
            <div class="point">
              <span class="n">{i + 1}</span>
              <input
                class="fx-field mono num"
                type="number"
                min="0"
                max="1"
                step="0.01"
                value={p[0].toFixed(2)}
                disabled={end}
                aria-label={`Input of point ${i + 1}`}
                onchange={(e) => put(movePoint(points, i, Number(e.currentTarget.value), p[1]))}
              />
              <span>→</span>
              <input
                class="fx-field mono num"
                type="number"
                min="0"
                max={top}
                step={top > 1 ? 1 : 0.01}
                value={outText(p[1])}
                aria-label={`Output of point ${i + 1}`}
                onchange={(e) =>
                  put(movePoint(points, i, p[0], Number(e.currentTarget.value) / top))}
              />
              {#if !end}
                <button
                  type="button"
                  class="fx-x"
                  aria-label={`Remove point ${i + 1}`}
                  onclick={() => put(removePoint(points, i))}
                >
                  ✕
                </button>
              {/if}
            </div>
          {/each}
          <button type="button" class="fx-sb add" onclick={() => put(addMiddlePoint(points, mode))}>
            + Point
          </button>
        </div>
      </div>
      <div>
        <div class="fx-lb">Test input</div>
        <div class="fx-row">
          <button
            type="button"
            class={["fx-sb", "solid", { on: moving }]}
            aria-pressed={moving}
            onclick={() => {
              still = testIn;
              moving = !moving;
            }}
          >
            {moving ? "Moving" : "Still"}
          </button>
          <input
            class="fx-grow"
            type="range"
            min="0"
            max="100"
            value={Math.round(testIn * 100)}
            aria-label="Test input"
            oninput={(e) => {
              moving = false;
              still = Number(e.currentTarget.value) / 100;
            }}
          />
        </div>
      </div>
    </div>
  </div>
  <p class="foot">
    Map covers what Range and Curve do, and any shape between. The output is shown in the units of
    the lane it writes; an input of another type is mapped by its range first.
  </p>
</Dialog>

<style>
  .intro {
    margin: 0;
    color: var(--muted);
  }
  .map {
    display: flex;
    flex-wrap: wrap;
    gap: 24px;
    align-items: flex-start;
  }
  .plane {
    box-sizing: border-box;
    max-width: 100%;
    overflow: auto;
    padding: 14px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--surface-2);
  }
  svg {
    display: block;
    touch-action: none;
    user-select: none;
  }
  .curve,
  .dot {
    pointer-events: none;
  }
  circle[role="button"] {
    cursor: grab;
  }
  text {
    fill: var(--faint);
    font-size: 11px;
  }
  text.axis {
    fill: var(--muted);
    font-size: 12px;
  }
  .readout {
    display: flex;
    justify-content: space-between;
    margin-top: 8px;
    font-size: 12px;
    color: var(--label);
  }
  .readout em {
    font-style: normal;
    color: var(--warn-text);
  }
  .side {
    flex: 1;
    min-width: 280px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: var(--surface-2);
  }
  .pick {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--muted);
  }
  .writes {
    color: var(--ok);
  }
  .fx-lb {
    margin-bottom: 6px;
  }
  .points {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .point {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--faint);
  }
  .n {
    width: 18px;
  }
  input.num {
    width: 72px;
  }
  .add {
    align-self: flex-start;
    margin-top: 4px;
  }
  .foot {
    margin: 0;
    font-size: var(--fs-small);
    color: var(--faint);
  }
</style>
