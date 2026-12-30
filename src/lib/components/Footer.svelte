<script lang="ts">
  import {
    app, cancel, FORMATS, measuring, openFolder, pending, pickFiles, pickFolder, pickOutput, removeTracks,
    runProgress, start, t,
  } from "../state.svelte";

  const waiting = $derived(measuring().length);
  const todo = $derived(pending().length);
  const run = $derived(runProgress());
  const total = $derived(app.tracks.length);
  const fraction = $derived(
    app.running ? run.fraction : waiting ? (total - waiting) / total : 0,
  );
</script>

<footer>
  <div class={["progress", { on: app.running || waiting > 0 }]}>
    <div style:transform="scaleX({fraction})"></div>
  </div>

  <div class="line">
    <div class="formats" role="radiogroup" aria-label={t("format")}>
      {#each FORMATS as f}
        <button
          role="radio"
          aria-checked={app.format === f}
          disabled={app.running}
          onclick={() => (app.format = f)}
        ><b>{f.toUpperCase()}</b><span>{t(f)}</span></button>
      {/each}
    </div>

    <div class="output">
      <span class="label">{t("output")}</span>
      <button class="path" disabled={app.running} title={app.output ?? undefined} onclick={pickOutput}>
        <bdi>{app.output ?? t("outputDefault")}</bdi>
      </button>
      {#if app.output && !app.running}
        <button class="reset" onclick={() => (app.output = null)}>{t("outputReset")}</button>
      {/if}
    </div>

    {#if app.running}
      <button class="go stop" disabled={app.cancelling} onclick={cancel}>
        {t(app.cancelling ? "cancelling" : "cancel")}
      </button>
    {:else}
      <button class="go" disabled={!todo || waiting > 0} onclick={start}>
        {todo ? t("start", { n: todo }) : total && !waiting && app.tracks.some((x) => x.status === "done") ? t("allDone") : t("startNone")}
      </button>
    {/if}
  </div>

  <div class="line meta">
    {#if total}
      <button class="btn" onclick={pickFiles}>{t("addFiles")}</button>
      <button class="btn" onclick={pickFolder}>{t("addFolder")}</button>
      <button class="btn" disabled={app.running} onclick={() => removeTracks(app.tracks.map((x) => x.id))}>{t("clear")}</button>
    {/if}
    <p role="status">
      {#if app.notice}
        {t(app.notice)}
      {:else if app.running}
        {t("working", { a: run.done, b: run.total })}
      {:else if waiting}
        {t("measuring", { a: total - waiting, b: total })}
      {:else if app.finished}
        <span class={{ good: !app.finished.cancelled && app.finished.ok > 0 }}>
          {t(app.finished.cancelled ? "cancelled" : "finished", { n: app.finished.ok })}
        </span>
        {#if app.finished.failed}<span class="bad">{t("failed", { n: app.finished.failed })}</span>{/if}
      {/if}
    </p>
    {#if app.finished?.ok && app.finished.dir}
      <button class="btn" onclick={() => openFolder(app.finished!.dir!)}>{t("openFolder")}</button>
    {/if}
  </div>
</footer>

<style>
  footer { position: relative; background: var(--panel); padding: 14px 20px; margin-top: 8px; }
  .progress { position: absolute; inset: 0 0 auto 0; height: 3px; opacity: 0; transition: opacity 200ms; overflow: hidden; }
  .progress.on { opacity: 1; }
  .progress div {
    height: 100%;
    background: var(--green);
    transform-origin: left;
    transition: transform 200ms linear;
  }
  .line { display: flex; align-items: center; gap: 20px; }
  .meta { gap: 8px; margin-top: 12px; min-height: 34px; }
  .formats { display: flex; background: var(--bg); border-radius: 8px; padding: 3px; }
  .formats button {
    padding: 5px 13px;
    border-radius: 6px;
    text-align: left;
    line-height: 1.2;
    transition: background 120ms;
  }
  .formats b { display: block; font: 600 15px/1.25 var(--figures); }
  .formats span { font-size: 12px; color: var(--muted); white-space: nowrap; }
  .formats button:hover:not(:disabled) { background: var(--panel); }
  .formats button[aria-checked="true"] { background: var(--blue); color: #04172e; }
  .formats button[aria-checked="true"] span { color: #04172e; }
  .formats button:disabled:not([aria-checked="true"]) { opacity: 0.5; }
  .output { flex: 1; min-width: 0; display: grid; grid-template-columns: minmax(0, auto) 1fr; column-gap: 10px; }
  .label { grid-column: 1 / -1; color: var(--muted); font-size: 12px; }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    text-decoration: underline;
    text-decoration-color: #555;
    text-underline-offset: 4px;
    line-height: 1.7;
  }
  .path:hover:not(:disabled) { text-decoration-color: var(--blue); }
  .reset { color: var(--muted); font-size: 13px; justify-self: start; white-space: nowrap; }
  .reset:hover { color: var(--text); }
  .go {
    height: 46px;
    min-width: 210px;
    padding: 0 22px;
    border-radius: 8px;
    background: var(--blue);
    color: #04172e;
    font-weight: 600;
    font-size: 15px;
    white-space: nowrap;
    transition: background 120ms, transform 120ms var(--ease);
  }
  .go:hover:not(:disabled) { background: #539fff; }
  .go:active:not(:disabled) { transform: scale(0.97); }
  .go:disabled { background: var(--raised); color: #8a8a8a; }
  .stop { background: var(--raised); color: var(--text); }
  .stop:hover:not(:disabled) { background: #333; }
  p { flex: 1; margin: 0 6px; color: var(--muted); text-align: right; display: flex; gap: 14px; justify-content: flex-end; }
  .good { color: var(--green); }
  .bad { color: var(--red); }
</style>
