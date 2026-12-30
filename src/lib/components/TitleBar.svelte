<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { app, t } from "../state.svelte";
  const win = getCurrentWindow();
</script>

<header data-tauri-drag-region>
  <span class="name" data-tauri-drag-region>Loudness Normalizer</span>
  <div class="lang" role="group" aria-label={t("language")}>
    {#each ["tr", "en"] as const as l}
      <button aria-pressed={app.lang === l} onclick={() => (app.lang = l)}>{l === "tr" ? "TR" : "EN"}</button>
    {/each}
  </div>
  <button class="win" aria-label={t("minimize")} onclick={() => win.minimize()}>
    <svg viewBox="0 0 10 10"><path d="M0 5.5h10" /></svg>
  </button>
  <button class="win" aria-label={t("maximize")} onclick={() => win.toggleMaximize()}>
    <svg viewBox="0 0 10 10"><path d="M.5.5h9v9h-9z" /></svg>
  </button>
  <button class="win close" aria-label={t("close")} onclick={() => win.close()}>
    <svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" /></svg>
  </button>
</header>

<style>
  header { display: flex; align-items: stretch; height: 36px; }
  .name { flex: 1; padding-left: 20px; align-self: center; color: var(--muted); font-size: 13px; }
  .lang { display: flex; align-items: center; margin-right: 8px; }
  .lang button { padding: 3px 7px; border-radius: 4px; font-size: 12px; color: var(--muted); transition: color 120ms; }
  .lang button:hover { color: var(--text); }
  .lang button[aria-pressed="true"] { color: var(--text); background: var(--raised); }
  .win { width: 46px; display: grid; place-items: center; transition: background 100ms; }
  .win:hover { background: #2a2a2a; }
  .win:focus-visible { outline-offset: -2px; }
  .close:hover { background: #c42b1c; }
  svg { width: 10px; height: 10px; fill: none; stroke: currentColor; }
</style>
