<script lang="ts">
  import {
    app, crushOf, fresh, gainOf, isCrushed, isSaved, num, pickFiles, pickFolder, removeTracks, t, type Track,
  } from "../state.svelte";
  import type { Key } from "../i18n";

  // Yalnızca görünen satırlar DOM'da bulunur.
  const ROW = 46;
  let top = $state(0);
  let viewport = $state(400);
  const first = $derived(Math.max(0, Math.min(Math.floor(top / ROW) - 4, app.tracks.length - 1)));
  const visible = $derived(app.tracks.slice(first, first + Math.ceil(viewport / ROW) + 8));

  function time(s: number) {
    const v = Math.round(s);
    const h = Math.floor(v / 3600);
    const m = Math.floor(v / 60) % 60;
    const sec = String(v % 60).padStart(2, "0");
    return h ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
  }
  const busy = (x: Track) => x.status === "analyzing" || x.status === "processing";
  const missed = (x: Track) => Math.abs(x.outLufs! - app.target) > 0.5;
</script>

<main>
  {#if app.tracks.length}
    <div class="head">
      <span>{t("song")}</span>
      <span class="n">{t("duration")}</span>
      <span class="n">{t("level")}</span>
      <span class="n">{t("peak")}</span>
      <span class="n">{t("gain")}</span>
      <span>{t("status")}</span>
      <span></span>
    </div>
    <div
      class="scroll"
      bind:clientHeight={viewport}
      onscroll={(e) => (top = e.currentTarget.scrollTop)}
    >
      <div class="canvas" role="list" style:height="{app.tracks.length * ROW}px">
        {#each visible as x, i (x.id)}
          <div
            class={["row", { enter: fresh.has(x.id) }]}
            style:--delay="{(fresh.get(x.id) ?? 0) * 22}ms"
            style:top="{(first + i) * ROW}px"
            role="listitem"
          >
            <span class="name" title="{x.folder}\{x.name}.{x.ext}">{x.name}<i>.{x.ext}</i></span>
            <span class="n dim">{x.duration === undefined ? "" : time(x.duration)}</span>
            <span class="n">{x.lufs === undefined ? "" : num(x.lufs)}</span>
            <span class="n dim">{x.peak === undefined ? "" : num(x.peak)}</span>
            <span class="n">{x.lufs === undefined ? "" : num(gainOf(x), 1, true)}</span>
            <span class="status">
              {#if x.status === "error"}
                <span class="bad" title={x.detail}>{t(`err_${x.error}` as Key)}</span>
              {:else if isSaved(x)}
                <span class={missed(x) ? "good warn" : "good"} title={missed(x) ? t("missed") : undefined}>
                  <svg viewBox="0 0 14 14"><path d="M2 7.5l3.4 3.4L12 4" /></svg>{num(x.outLufs!)} LUFS
                </span>
              {:else if busy(x)}
                {t(x.status as Key)}
              {:else if x.status === "waiting" || x.status === "queued"}
                <span class="dim">{t("waiting")}</span>
              {:else if isCrushed(x)}
                <span class="warn" title={t("crushedHint", { n: num(crushOf(x), 0) })}>{t("crushed")}</span>
              {:else}
                <span class="dim">{t("ready")}</span>
              {/if}
            </span>
            <button class="x" disabled={app.running} aria-label={t("remove")} title={t("remove")} onclick={() => removeTracks([x.id])}>
              <svg viewBox="0 0 10 10"><path d="M1 1l8 8M9 1L1 9" /></svg>
            </button>
            {#if busy(x)}<div class="bar" style:transform="scaleX({x.progress})"></div>{/if}
          </div>
        {/each}
      </div>
    </div>
  {:else}
    <div class="empty">
      <h1>{t("emptyTitle")}</h1>
      <p>{t("emptyBody")}</p>
      <div>
        <button class="btn primary" onclick={pickFiles}>{t("addFiles")}</button>
        <button class="btn" onclick={pickFolder}>{t("addFolder")}</button>
      </div>
    </div>
  {/if}
</main>

<style>
  main { display: flex; flex-direction: column; min-height: 0; padding: 0 8px 0 20px; }
  .head, .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 64px 64px 82px 72px 200px 30px;
    gap: 14px;
    align-items: center;
  }
  .head { padding: 8px 12px; color: var(--muted); font-size: 13px; }
  .scroll { flex: 1; overflow-y: scroll; min-height: 0; }
  .canvas { position: relative; }
  .row {
    position: absolute;
    inset-inline: 0;
    height: 44px;
    padding: 0 0 0 12px;
    background: var(--panel);
    border-radius: 6px;
    overflow: hidden;
    transition: background 100ms;
  }
  .row:hover { background: #202020; }
  .enter { animation: enter 240ms var(--ease) var(--delay) backwards; }
  @keyframes enter { from { opacity: 0; transform: translateY(12px); } }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name i { font-style: normal; color: #757575; }
  .n { text-align: right; font-family: var(--figures); font-size: 15px; font-variant-numeric: tabular-nums; }
  .head .n { font: inherit; }
  .dim { color: var(--muted); }
  .status, .bad { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bad { color: var(--red); }
  .good { color: var(--green); }
  .warn { color: var(--amber); }
  .good svg { width: 14px; height: 14px; margin-right: 6px; vertical-align: -2px; fill: none; stroke: currentColor; stroke-width: 2; stroke-dasharray: 16; animation: tick 220ms ease-out; }
  @keyframes tick { from { stroke-dashoffset: 16; } }
  .x { width: 28px; height: 28px; display: grid; place-items: center; border-radius: 4px; color: var(--muted); opacity: 0; transition: opacity 100ms; }
  .row:hover .x, .x:focus-visible { opacity: 1; }
  .x:hover { color: var(--text); background: #333; }
  .x:disabled { visibility: hidden; }
  .x svg { width: 10px; height: 10px; stroke: currentColor; stroke-width: 1.4; }
  .bar {
    position: absolute;
    inset: auto 0 0 0;
    height: 2px;
    background: var(--blue);
    transform-origin: left;
    transition: transform 160ms linear;
  }
  .empty { margin: auto; text-align: center; padding-right: 12px; }
  h1 { font: 600 30px/1.2 var(--figures); margin: 0 0 6px; }
  .empty p { margin: 0 0 20px; color: var(--muted); }
  .empty div { display: flex; gap: 8px; justify-content: center; }
  .primary { background: var(--blue); color: #04172e; font-weight: 600; }
  .primary:hover:not(:disabled) { background: #539fff; }
</style>
