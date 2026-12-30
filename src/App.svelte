<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount } from "svelte";
  import Footer from "./lib/components/Footer.svelte";
  import Stage from "./lib/components/Stage.svelte";
  import TitleBar from "./lib/components/TitleBar.svelte";
  import TrackList from "./lib/components/TrackList.svelte";
  import { addPaths, app, persist, t } from "./lib/state.svelte";

  let dragging = $state(false);

  $effect(persist);
  $effect(() => {
    document.documentElement.lang = app.lang;
  });

  onMount(() => {
    const un = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "enter") dragging = true;
      else if (payload.type === "leave") dragging = false;
      else if (payload.type === "drop") {
        dragging = false;
        addPaths(payload.paths);
      }
    });
    return () => un.then((f) => f());
  });
</script>

<div class="shell">
  <TitleBar />
  <Stage />
  <TrackList />
  <Footer />
</div>

<div class={["drop", { on: dragging }]} aria-hidden={!dragging}>
  <p>{t("dropTitle")}</p>
</div>

<style>
  .shell {
    height: 100%;
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr) auto;
  }
  .drop {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(18 18 18 / 0.86);
    opacity: 0;
    pointer-events: none;
    transition: opacity 140ms;
    z-index: 10;
  }
  .drop::before {
    content: "";
    position: absolute;
    inset: 10px;
    border: 2px solid var(--blue);
    border-radius: 10px;
    box-shadow: inset 0 0 90px rgb(45 140 255 / 0.35), 0 0 24px rgb(45 140 255 / 0.4);
    transform: scale(1.03);
    transition: transform 220ms var(--ease);
  }
  .drop.on { opacity: 1; }
  .drop.on::before { transform: none; }
  .drop p {
    margin: 0;
    font: 600 34px var(--figures);
    transform: translateY(10px);
    transition: transform 220ms var(--ease);
  }
  .drop.on p { transform: none; }
</style>
