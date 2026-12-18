<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    getDetails,
    img,
    watchlistAdd,
    watchlistContains,
    watchlistRemove,
    type Card,
  } from "$lib/api";
  import { openDetails, play } from "$lib/browse";
  import { toastError } from "$lib/stores/toast.svelte";
  import Icon from "./Icon.svelte";

  let { card }: { card: Card } = $props();

  const DWELL_MS = 400;

  let active = $state(false);
  let inList = $state<boolean | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let loaded = false;

  // Lazy and once per card: watchlist state plus a fire-and-forget details prefetch.
  function warm() {
    if (loaded) return;
    loaded = true;
    void getDetails(card.media, card.id).catch(() => {});
    watchlistContains(card.media, card.id)
      .then((v) => (inList = v))
      .catch(() => {});
  }

  // Touch has no hover: a held finger must not open the panel; a tap opens details.
  function enter(e: PointerEvent) {
    if (e.pointerType !== "mouse") return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      active = true;
      warm();
    }, DWELL_MS);
  }

  function leave() {
    clearTimeout(timer);
    active = false;
  }

  function focused(e: FocusEvent) {
    if ((e.target as HTMLElement).matches(":focus-visible")) warm();
  }

  async function toggleList() {
    const was = inList === true;
    inList = !was;
    try {
      if (was) await watchlistRemove(card.media, card.id);
      else await watchlistAdd(card);
    } catch (e) {
      inList = was;
      toastError(e);
    }
  }

  onDestroy(() => clearTimeout(timer));
</script>

<div class="item" class:ranked={card.rank != null}>
  {#if card.rank != null}
    <span class="rank" aria-hidden="true">{card.rank}</span>
  {/if}
  <div
    class="card"
    data-hover-card
    class:on={active}
    role="group"
    onpointerenter={enter}
    onpointerleave={leave}
    onfocusin={focused}
  >
    <button class="open" data-nav onclick={() => openDetails(card.media, card.id)}>
      {#if card.poster}
        <img src={img("w342", card.poster)} alt={card.title} loading="lazy" decoding="async" />
      {:else}
        <span class="noart">{card.title}</span>
      {/if}
    </button>
    <div class="panel">
      <div class="actions">
        <button class="round play" aria-label="Play {card.title}" onclick={() => play(card.media, card.id)}>
          <Icon name="play" />
        </button>
        <button
          class="round"
          aria-label="My List"
          aria-pressed={inList === true}
          onclick={toggleList}
        >
          <Icon name={inList ? "check" : "plus"} />
        </button>
      </div>
      <b>{card.title}</b>
      <small>
        {#if card.rating > 0}<span class="score">★ {card.rating.toFixed(1)}</span>{/if}
        {#if card.year}<span>{card.year}</span>{/if}
      </small>
    </div>
  </div>
</div>

<style>
  .item {
    flex: 0 0 auto;
    display: flex;
    align-items: flex-end;
    width: var(--card-w, 168px);
  }
  .item.ranked {
    width: auto;
    --card-w: 146px;
  }
  .rank {
    font-weight: 900;
    font-variation-settings: "wdth" 62;
    font-size: 190px;
    line-height: 0.78;
    color: var(--bg);
    -webkit-text-stroke: 3px var(--bronze);
    margin-right: -26px;
    letter-spacing: -0.06em;
    user-select: none;
  }
  .card {
    position: relative;
    width: var(--card-w, 168px);
    aspect-ratio: 2 / 3;
    border-radius: var(--r-md);
    background: var(--surface);
    transition:
      transform var(--t-med) var(--ease),
      box-shadow var(--t-med) var(--ease);
  }
  .item:not(.ranked) .card {
    width: 100%;
  }
  .card.on,
  .card:has(:focus-visible) {
    transform: scale(1.08);
    z-index: 3;
    box-shadow: var(--shadow-card);
  }
  .open {
    display: block;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--r-md);
    background: none;
    cursor: pointer;
    overflow: hidden;
  }
  /* Inset: the row clips overflow and the card scales, so an outer ring would be cut off. */
  .open:focus-visible {
    outline-offset: -3px;
  }
  .open img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .noart {
    display: grid;
    place-items: center;
    height: 100%;
    padding: var(--s3);
    color: var(--muted);
    font-size: var(--fs-sm);
    text-align: center;
  }
  .panel {
    position: absolute;
    left: 0;
    right: 0;
    top: 100%;
    margin-top: -8px;
    padding: var(--s3);
    border-radius: 0 0 var(--r-md) var(--r-md);
    background: linear-gradient(180deg, var(--panel-top), var(--surface));
    opacity: 0;
    transform: translateY(-6px);
    pointer-events: none;
    transition:
      opacity var(--t-med) var(--ease),
      transform var(--t-med) var(--ease);
  }
  .card.on .panel,
  .card:has(:focus-visible) .panel {
    opacity: 1;
    transform: none;
    pointer-events: auto;
  }
  .actions {
    display: flex;
    gap: var(--s2);
    margin-bottom: var(--s2);
  }
  .round {
    width: 30px;
    height: 30px;
    display: grid;
    place-items: center;
    padding: 0;
    border-radius: var(--r-pill);
    border: 1.5px solid var(--muted);
    background: none;
    color: var(--text);
    cursor: pointer;
    transition: transform var(--t-fast) var(--ease);
  }
  .round:active {
    transform: scale(0.92);
  }
  .round.play {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .round :global(svg) {
    width: 15px;
    height: 15px;
  }
  b {
    display: block;
    font-size: var(--fs-sm);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    display: flex;
    gap: var(--s2);
    color: var(--muted);
    font-size: var(--fs-xs);
  }
  .score {
    color: var(--brass);
    font-weight: 650;
  }

  @media (max-width: 599px) {
    .item {
      width: var(--card-w, 116px);
    }
    .card {
      width: var(--card-w, 116px);
    }
    .item.ranked {
      --card-w: 104px;
    }
    .rank {
      font-size: 128px;
      -webkit-text-stroke-width: 2px;
      margin-right: -16px;
    }
  }
</style>
