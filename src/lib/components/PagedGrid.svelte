<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getRailPage, type Card as CardData, type RailKey } from "$lib/api";
  import { toastError } from "$lib/stores/toast.svelte";
  import PosterGrid from "./PosterGrid.svelte";

  /** Mount under `{#key}` per rail: one instance pages through one key. */
  let { railKey }: { railKey: RailKey } = $props();

  /** Pages load on scroll up to here (about 100 titles); past it, a button keeps RAM in check. */
  const AUTO_PAGES = 5;
  /** How far below the viewport the next page starts loading. */
  const AHEAD_PX = 600;

  let cards = $state<CardData[]>([]);
  let loaded = $state(0);
  let total = $state(1);
  let busy = $state(false);
  let failed = $state(false);
  let sentinel = $state<HTMLElement>();

  const seen = new Set<string>();
  let gone = false;

  const done = $derived(loaded > 0 && loaded >= total);
  const auto = $derived(loaded < AUTO_PAGES);

  function nearBottom() {
    return !!sentinel && sentinel.getBoundingClientRect().top < innerHeight + AHEAD_PX;
  }

  async function more() {
    if (busy || done || gone) return;
    busy = true;
    failed = false;
    try {
      const r = await getRailPage(railKey, loaded + 1);
      if (gone) return;
      total = r.total_pages;
      loaded = r.page;
      // TMDB lists reshuffle between requests, so a title can reappear on a later page.
      for (const c of r.items) {
        const k = c.media + c.id;
        if (!seen.has(k)) {
          seen.add(k);
          cards.push(c);
        }
      }
    } catch (e) {
      if (gone) return;
      failed = true;
      if (loaded === 0) toastError(e);
    } finally {
      busy = false;
    }
    // The observer only fires on a change, so keep going while the sentinel is still in reach.
    await tick();
    if (!gone && !failed && auto && nearBottom()) void more();
  }

  onMount(() => {
    void more();
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && auto && !failed) void more();
      },
      { rootMargin: `0px 0px ${AHEAD_PX}px 0px` },
    );
    if (sentinel) io.observe(sentinel);
    return () => {
      gone = true;
      io.disconnect();
    };
  });
</script>

{#if loaded === 0}
  {#if failed}
    <div class="foot">
      <p>Couldn't load this list.</p>
      <button class="btn btn-quiet" onclick={more}>Retry</button>
    </div>
  {:else}
    <PosterGrid loading />
  {/if}
{:else if cards.length === 0}
  <p class="foot">Nothing here yet.</p>
{:else}
  <PosterGrid {cards} />
{/if}

<div class="sentinel" bind:this={sentinel} aria-hidden="true"></div>

{#if loaded > 0 && !done}
  <div class="foot" aria-live="polite">
    {#if failed}
      <p>Couldn't load more.</p>
      <button class="btn btn-quiet" onclick={more}>Retry</button>
    {:else if busy}
      <p class="loading">Loading more…</p>
    {:else if !auto}
      <button class="btn btn-quiet" onclick={more}>Load more</button>
    {/if}
  </div>
{/if}

<style>
  .sentinel {
    height: 1px;
  }
  .foot {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s4);
    margin: 0;
    padding: 0 var(--gutter) var(--s8);
    color: var(--muted);
    text-align: center;
  }
  .foot p {
    margin: 0;
  }
  .loading {
    animation: pulse 1.4s ease-in-out infinite alternate;
  }
  @keyframes pulse {
    to {
      opacity: 0.55;
    }
  }
</style>
