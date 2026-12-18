<script lang="ts">
  import type { Snippet } from "svelte";
  import { railNav } from "$lib/focus";
  import Icon from "./Icon.svelte";

  let {
    title,
    count,
    onseeall,
    children,
  }: {
    /** Undefined while loading: a placeholder bar holds the heading's space. */
    title?: string;
    count: number;
    /** Shows a "See all" control in the heading row. */
    onseeall?: () => void;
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

  /** Pages by whole cards: the first card cut off on that side lands at the gutter. */
  function page(dir: 1 | -1) {
    if (!row) return;
    const pad = parseFloat(getComputedStyle(row).paddingLeft);
    const span = row.clientWidth - 2 * pad;
    const cells = [...row.children] as HTMLElement[];
    const left = row.scrollLeft;
    let target: number;
    if (dir > 0) {
      const end = left + pad + span;
      const next = cells.find((c) => c.offsetLeft + c.offsetWidth > end + 1);
      target = next ? next.offsetLeft - pad : left + span;
    } else {
      const goal = left - span;
      const first = cells.find((c) => c.offsetLeft - pad >= goal - 1);
      target = first ? first.offsetLeft - pad : 0;
    }
    // A card wider than the view would otherwise leave the row where it is.
    if (dir * (target - left) < 1) target = left + dir * span;
    const smooth = !matchMedia("(prefers-reduced-motion: reduce)").matches;
    row.scrollTo({ left: Math.max(0, target), behavior: smooth ? "smooth" : "auto" });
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
  <div class="head">
    {#if title}
      <h2>{title}</h2>
      {#if onseeall}
        <button class="see-all" data-see-all aria-label="See all: {title}" onclick={onseeall}>
          See all<Icon name="back" />
        </button>
      {/if}
    {:else}
      <div class="h-skel"></div>
    {/if}
  </div>
  <div class="track">
    {#if !atStart}
      <button class="arrow left" aria-label="Scroll left" onclick={() => page(-1)}><Icon name="back" /></button>
    {/if}
    {#if !atEnd}
      <button class="arrow right" aria-label="Scroll right" onclick={() => page(1)}><Icon name="back" /></button>
    {/if}
    <div class="row" bind:this={row} onscroll={measure} use:railNav>
      {@render children()}
    </div>
  </div>
</section>

<style>
  .rail {
    /* Room under the cards for the hover panel; the arrows stop where it starts. */
    --panel-room: 116px;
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
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--s4);
    margin: 0 var(--gutter) var(--s3);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-lg);
    font-weight: 700;
    letter-spacing: 0.005em;
    color: var(--brass);
  }
  .see-all {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px 4px;
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    color: var(--muted);
    font-size: var(--fs-sm);
    font-weight: 600;
    cursor: pointer;
    transition: color var(--t-fast) var(--ease);
  }
  .see-all :global(svg) {
    width: 14px;
    height: 14px;
    transform: scaleX(-1);
    transition: transform var(--t-fast) var(--ease);
  }
  .see-all:hover,
  .see-all:focus-visible {
    color: var(--accent-hi);
  }
  .see-all:hover :global(svg) {
    transform: scaleX(-1) translateX(-2px);
  }
  .h-skel {
    width: 180px;
    height: 22px;
    border-radius: var(--r-sm);
    background: var(--raise);
  }
  .track {
    position: relative;
  }
  /* content-visibility clips to the section box, so the hover panel (about 90px plus scale growth) needs real padding. */
  .row {
    display: flex;
    gap: 10px;
    padding: var(--s3) var(--gutter) var(--panel-room);
    position: relative;
    overflow-x: auto;
    /* Only sideways: a vertical swipe over a rail must scroll the page, not the rail. */
    overflow-y: hidden;
    overscroll-behavior-x: contain;
    scrollbar-width: none;
  }
  .row::-webkit-scrollbar {
    display: none;
  }
  /* Spans the cards exactly: from the row's top padding down to the panel room. */
  .arrow {
    position: absolute;
    top: var(--s3);
    bottom: var(--panel-room);
    z-index: 4;
    width: 44px;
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

  /* Touch swipes the row natively and has no hover panel to make room for.
     Galaxy phones report hover support, so a coarse pointer counts as touch too. */
  @media (hover: none), (pointer: coarse) {
    .arrow {
      display: none;
    }
    .rail {
      --panel-room: var(--s3);
      margin-bottom: var(--s5);
    }
    .row {
      scroll-snap-type: x proximity;
      scroll-padding-inline: var(--gutter);
    }
    .row > :global(*) {
      scroll-snap-align: start;
    }
  }
  /* TV remotes show the focused card's panel, so they need its room back. */
  :global(html[data-remote]) .rail {
    --panel-room: 116px;
    margin-bottom: -64px;
  }
  @media (max-width: 599px) {
    .rail {
      contain-intrinsic-size: auto 250px;
    }
    .row {
      gap: var(--s2);
    }
    h2 {
      font-size: 17px;
    }
  }
</style>
