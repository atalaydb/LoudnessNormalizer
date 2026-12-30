<script lang="ts">
  // Ses sahnesi: bütün alan hedef kaydırıcısıdır. Her nokta bir şarkıdır ve ölçülen
  // seviyesinde durur; kaydedilince hedef çizgisine uçar.
  import { onMount } from "svelte";
  import { app, clamp, isCrushed, isSaved, MAX, MIN, num, PRESETS, t } from "../state.svelte";

  const LOW = -30;
  const HIGH = 0;
  const PAD = 34;
  const TICKS = [-30, -25, -20, -15, -10, -5, 0];

  let stage: HTMLElement;
  let canvas: HTMLCanvasElement;
  let width = $state(1000);
  let height = $state(150);
  let grabbing = $state(false);

  const x = (db: number) =>
    PAD + ((Math.min(HIGH, Math.max(LOW, db)) - LOW) / (HIGH - LOW)) * (width - PAD * 2);

  interface Dot { x: number; y: number; done: number }
  const dots = new Map<number, Dot>();
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  let line = NaN;
  let frame = 0;
  let last = 0;

  function wake() {
    if (!frame) {
      last = performance.now();
      frame = requestAnimationFrame(draw);
    }
  }

  function draw(now: number) {
    frame = 0;
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now;
    const k = calm.matches ? 1 : 1 - Math.exp(-dt * 14);
    const slow = calm.matches ? 1 : 1 - Math.exp(-dt * 8);
    let moving = false;
    const ease = (from: number, to: number, f: number) => {
      if (Math.abs(to - from) < 0.3) return to;
      moving = true;
      return from + (to - from) * f;
    };

    const dpr = devicePixelRatio;
    const w = Math.round(width * dpr);
    const h = Math.round(height * dpr);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const c = canvas.getContext("2d")!;
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    c.clearRect(0, 0, width, height);

    const goal = x(app.target);
    line = Number.isNaN(line) ? goal : ease(line, goal, calm.matches ? 1 : 1 - Math.exp(-dt * 30));

    const top = 14;
    const span = height - 28;
    // Çok şarkıda izler üst üste binip bloklaşmasın.
    const trail = Math.max(0.06, Math.min(0.5, 20 / app.tracks.length));
    const r = app.tracks.length > 250 ? 2.5 : app.tracks.length > 80 ? 3.5 : 5;
    for (const track of app.tracks) {
      if (track.lufs === undefined) continue;
      const saved = isSaved(track);
      const tx = x(saved ? track.outLufs! : track.lufs);
      let d = dots.get(track.id);
      if (!d) {
        // Altın oran dizisi noktaları dikeyde üst üste binmeden dağıtır.
        d = { x: PAD, y: top + ((track.id * 0.61803) % 1) * span, done: 0 };
        dots.set(track.id, d);
      }
      d.x = ease(d.x, tx, slow);
      const goalDone = saved ? 1 : 0;
      if (Math.abs(goalDone - d.done) > 0.01) {
        d.done += (goalDone - d.done) * k;
        moving = true;
      } else d.done = goalDone;

      if (d.done < 1) {
        // Şarkının kat edeceği yol
        const g = c.createLinearGradient(d.x, 0, line, 0);
        const rgb = isCrushed(track) ? "255,181,46" : "45,140,255";
        g.addColorStop(0, `rgba(${rgb},${trail * (1 - d.done)})`);
        g.addColorStop(1, `rgba(${rgb},0)`);
        c.strokeStyle = g;
        c.lineWidth = Math.max(1, r * 0.5);
        c.beginPath();
        c.moveTo(d.x, d.y);
        c.lineTo(line, d.y);
        c.stroke();
      }
      c.fillStyle = d.done > 0.5 ? "#39ff14" : isCrushed(track) ? "#ffb52e" : "#2d8cff";
      c.beginPath();
      c.arc(d.x, d.y, r + Math.sin(d.done * Math.PI) * 3, 0, Math.PI * 2);
      c.fill();
    }
    if (dots.size > app.tracks.length) {
      const live = new Set(app.tracks.map((v) => v.id));
      for (const id of dots.keys()) if (!live.has(id)) dots.delete(id);
    }
    if (moving) frame = requestAnimationFrame(draw);
  }

  // Çizimi etkileyen her değer burada okunur; yalnızca değişince kare istenir.
  $effect(() => {
    void [app.target, app.format, app.output, width, height];
    for (const v of app.tracks) void [v.lufs, v.outLufs, v.status, v.savedAs];
    wake();
  });
  onMount(() => () => cancelAnimationFrame(frame));

  function seek(e: PointerEvent) {
    const box = stage.getBoundingClientRect();
    const f = (e.clientX - box.left - PAD) / (box.width - PAD * 2);
    app.target = clamp(LOW + f * (HIGH - LOW));
  }
  function down(e: PointerEvent) {
    if (app.running || e.button !== 0) return;
    grabbing = true;
    stage.setPointerCapture(e.pointerId);
    seek(e);
  }
  function key(e: KeyboardEvent) {
    if (app.running) return;
    const step: Record<string, number> = {
      ArrowLeft: -0.5, ArrowDown: -0.5, ArrowRight: 0.5, ArrowUp: 0.5, PageDown: -2, PageUp: 2, Home: -99, End: 99,
    };
    if (e.key in step) {
      e.preventDefault();
      app.target = clamp(app.target + step[e.key]);
    }
  }
</script>

<section class={{ locked: app.running }}>
  <div
    class={["stage", { grabbing }]}
    bind:this={stage}
    bind:clientWidth={width}
    bind:clientHeight={height}
    role="slider"
    tabindex="0"
    aria-label={t("target")}
    aria-valuemin={MIN}
    aria-valuemax={MAX}
    aria-valuenow={app.target}
    aria-valuetext="{num(app.target)} LUFS"
    aria-disabled={app.running}
    onpointerdown={down}
    onpointermove={(e) => grabbing && seek(e)}
    onpointerup={() => (grabbing = false)}
    onpointercancel={() => (grabbing = false)}
    onkeydown={key}
  >
    <div class="range" style:left="{x(MIN)}px" style:width="{x(MAX) - x(MIN)}px"></div>
    <canvas bind:this={canvas}></canvas>
    <div class="marker" style:transform="translateX({x(app.target)}px)">
      <div class="value">{num(app.target)}<small>LUFS</small></div>
      <div class="beam"></div>
      <div class="grip"></div>
    </div>
  </div>
  <div class="scale" aria-hidden="true">
    {#each TICKS as v}<span class={{ out: v < MIN || v > MAX }} style:left="{x(v)}px">{v}</span>{/each}
  </div>

  <div class="presets" role="group" aria-label={t("presets")}>
    {#each PRESETS as p}
      <button disabled={app.running} aria-pressed={app.target === p.value} onclick={() => (app.target = p.value)}>
        {t(p.key)} <b>{p.value}</b>
      </button>
    {/each}
  </div>
</section>

<style>
  section { padding: 66px 20px 14px; }
  .stage {
    position: relative;
    height: 150px;
    background: var(--panel);
    border-radius: 10px;
    cursor: ew-resize;
    touch-action: none;
  }
  .locked .stage { cursor: default; }
  .range { position: absolute; inset-block: 0; background: #202020; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
  .marker {
    position: absolute;
    inset-block: 0;
    left: 0;
    width: 0;
    transition: transform 160ms var(--ease);
    pointer-events: none;
  }
  .grabbing .marker { transition-duration: 40ms; }
  .value {
    position: absolute;
    bottom: calc(100% + 6px);
    transform: translateX(-50%);
    font: 600 46px/1 var(--figures);
    white-space: nowrap;
  }
  .value small { font-size: 15px; font-weight: 400; color: var(--muted); margin-left: 6px; }
  .beam {
    position: absolute;
    inset-block: 0;
    left: -1px;
    width: 2px;
    background: var(--green);
    box-shadow: 0 0 14px rgb(57 255 20 / 0.55);
  }
  .grip {
    position: absolute;
    left: -8px;
    bottom: -8px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--green);
    border: 3px solid var(--bg);
    transition: transform 140ms var(--ease);
  }
  .stage:hover .grip { transform: scale(1.2); }
  .grabbing .grip { transform: scale(1.45); }
  .locked .grip { transform: scale(0); }
  .scale { position: relative; height: 30px; font: 13px var(--figures); }
  .scale span { position: absolute; top: 10px; transform: translateX(-50%); }
  .scale .out { color: #6f6f6f; }
  .presets { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }
  .presets button {
    height: 32px;
    padding: 0 12px;
    border-radius: 16px;
    background: var(--panel);
    color: #c9c9c9;
    transition: background 120ms, color 120ms, transform 120ms var(--ease);
  }
  .presets b { font: 600 14px var(--figures); margin-left: 4px; color: var(--text); }
  .presets button:hover:not(:disabled) { background: var(--raised); }
  .presets button:active:not(:disabled) { transform: scale(0.96); }
  .presets button[aria-pressed="true"] { background: var(--green); color: #0c1f08; }
  .presets button[aria-pressed="true"] b { color: inherit; }
  .presets button:disabled:not([aria-pressed="true"]) { opacity: 0.5; }
</style>
