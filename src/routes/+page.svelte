<script lang="ts">
  // TEMPORARY Task 2 spike page — removed before merge.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";

  const providers = ["vixsrc", "vidfast", "vidking", "vidrock", "vidsrc_mov", "vidcore", "vsembed"];
  const BAR = 48;
  let provider = $state("vixsrc");
  let kind = $state<"movie" | "tv">("movie");
  let open = $state(false);
  let url = $state("");
  let error = $state("");
  let events = $state<string[]>([]);

  const inset = () => ({ top: BAR, css_width: window.innerWidth });

  async function play() {
    error = "";
    const req =
      kind === "movie"
        ? { media: "movie", tmdb_id: 603, imdb_id: null, season: null, episode: null, provider }
        : { media: "tv", tmdb_id: 1399, imdb_id: null, season: 1, episode: 1, provider };
    try {
      url = await invoke<string>("player_open", { req, inset: inset() });
      open = true;
    } catch (e) {
      error = JSON.stringify(e);
    }
  }

  async function close() {
    await invoke("player_close");
    open = false;
  }

  onMount(() => {
    const onResize = () => open && invoke("player_bounds", { inset: inset() });
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && open && close();
    window.addEventListener("resize", onResize);
    window.addEventListener("keydown", onKey);
    const un = listen<any>("player:event", (e) => {
      if (e.payload?.patina === "esc") close();
      events = [JSON.stringify(e.payload).slice(0, 300), ...events].slice(0, 30);
    });
    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("keydown", onKey);
      un.then((f) => f());
    };
  });
</script>

<div class="bar">
  <select bind:value={provider}>{#each providers as p}<option>{p}</option>{/each}</select>
  <select bind:value={kind}><option value="movie">Movie 603</option><option value="tv">TV 1399 S1E1</option></select>
  <button onclick={play}>Open</button>
  <button onclick={close} disabled={!open}>Close (Esc)</button>
  <span class="url">{url}</span>
  {#if error}<span class="err">{error}</span>{/if}
</div>
<pre class="log">{events.join("\n")}</pre>

<style>
  :global(html, body) { margin: 0; background: #0b0a09; color: #eee; font: 13px system-ui; }
  .bar { height: 48px; display: flex; gap: 8px; align-items: center; padding: 0 12px; box-sizing: border-box; }
  .url { opacity: .6; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .err { color: #f77; }
  .log { padding: 12px; opacity: .7; }
</style>
