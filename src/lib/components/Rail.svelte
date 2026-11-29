<script lang="ts">
  import type { Snippet } from "svelte";
  import { railNav } from "$lib/focus";
  import Icon from "./Icon.svelte";

  let {
    title,
    count,
    children,
  }: {
    /** Undefined while loading: a placeholder bar holds the heading's space. */
    title?: string;
    count: number;
    children: Snippet;
  } = $props();

  let row = $state<HTMLElement>();
  let atStart = $state(true);
  let atEnd = $state(true);

  function measure() {
    if (!row) return;
    atStart = row.scrollLeft <= 1;
    atEnd = row.scrollLeft + row.clientWidth >= row.scrollWidth - 1;
  }

  function page(dir: 1 | -1) {
    row?.scrollBy({ left: dir * row.clientWidth * 0.9, behavior: "smooth" });
  }

  $effect(() => {
    count;
    if (!row) return;
    const f = requestAnimationFrame(measure);
    const ro = new ResizeObserver(measure);
    ro.observe(row);
    return () => {
      cancelAnimationFrame(f);
      ro.disconnect();
    };
  });
</script>

<section class="rail">
  {#if title}
    <h2>{title}</h2>
  {:else}
    <div class="h-skel"></div>
  {/if}
  {#if !atStart}
    <button class="arrow left" aria-label="Scroll left" onclick={() => page(-1)}><Icon name="back" /></button>
  {/if}
  {#if !atEnd}
    <button class="arrow right" aria-label="Scroll right" onclick={() => page(1)}><Icon name="back" /></button>
  {/if}
  <div class="row" bind:this={row} onscroll={measure} use:railNav>
    {@render children()}
  </div>
</section>

<style>
  .rail {
    position: relative;
    content-visibility: auto;
    /* Heading, 252px poster row and hover-panel room. */
    contain-intrinsic-size: auto 414px;
    /* Pulls the next rail up into the panel room below the row, keeping the rhythm. */
    margin-bottom: -64px;
  }
  .rail:hover,
  .rail:focus-within {
    z-index: 2;
  }
  h2 {
    margin: 0 var(--gutter) var(--s3);
    font-size: var(--fs-lg);
    font-weight: 700;
    letter-spacing: 0.005em;
    color: var(--brass);
  }
  .h-skel {
    width: 180px;
    height: 22px;
    margin: 0 var(--gutter) var(--s3);
    border-radius: var(--r-sm);
    background: var(--raise);
  }
  /* content-visibility clips to the section box, so the hover panel (about 90px plus scale growth) needs real padding. */
  .row {
    display: flex;
    gap: 10px;
    padding: var(--s3) var(--gutter) 116px;
    overflow-x: auto;
    scroll-snap-type: x mandatory;
    scroll-padding-inline: var(--gutter);
    scrollbar-width: none;
  }
  .row::-webkit-scrollbar {
    display: none;
  }
  .arrow {
    position: absolute;
    top: 48px;
    z-index: 4;
    width: 44px;
    height: 200px;
    max-height: 60%;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    color: var(--text);
    cursor: pointer;
    opacity: 0;
    transition: opacity var(--t-med) var(--ease);
  }
  .arrow :global(svg) {
    width: 28px;
    height: 28px;
  }
  .left {
    left: 0;
    background: linear-gradient(90deg, var(--scrim), transparent);
  }
  .right {
    right: 0;
    background: linear-gradient(270deg, var(--scrim), transparent);
  }
  .right :global(svg) {
    transform: scaleX(-1);
  }
  .rail:hover .arrow,
  .arrow:focus-visible {
    opacity: 1;
  }
</style>
