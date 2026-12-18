<script lang="ts">
  import { continueRemove, img, type ContinueEntry } from "$lib/api";
  import { openDetails, play } from "$lib/browse";
  import { toastError } from "$lib/stores/toast.svelte";
  import Icon from "./Icon.svelte";

  let { entry, onremoved }: { entry: ContinueEntry; onremoved: () => void } = $props();

  const label = $derived(
    entry.media === "tv" && entry.season != null && entry.episode != null
      ? `S${entry.season} · E${entry.episode}`
      : "Movie",
  );

  async function remove() {
    try {
      await continueRemove(entry.media, entry.tmdb_id);
      onremoved();
    } catch (e) {
      toastError(e);
    }
  }
</script>

<div class="card" role="group" data-hover-card>
  <button class="open" data-nav onclick={() => openDetails(entry.media, entry.tmdb_id)}>
    {#if entry.backdrop}
      <img src={img("w780", entry.backdrop)} alt="" loading="lazy" decoding="async" />
    {/if}
    <span class="label">
      {entry.title}
      <small>{label}</small>
    </span>
  </button>
  <button
    class="round resume"
    aria-label="Resume {entry.title}"
    onclick={() => play(entry.media, entry.tmdb_id, entry.season, entry.episode)}
  >
    <Icon name="play" />
  </button>
  <button class="icon-btn remove" aria-label="Remove {entry.title} from Continue Watching" onclick={remove}>
    <Icon name="close" />
  </button>
  <div class="progress" aria-hidden="true">
    {#if entry.progress != null}
      <i style:width="{Math.round(Math.min(1, Math.max(0, entry.progress)) * 100)}%"></i>
    {/if}
  </div>
</div>

<style>
  .card {
    position: relative;
    flex: 0 0 auto;
    width: 300px;
    aspect-ratio: 16 / 9;
    border-radius: var(--r-md);
    background: var(--surface);
    transition:
      transform var(--t-med) var(--ease),
      box-shadow var(--t-med) var(--ease);
  }
  .card:hover,
  .card:has(:focus-visible) {
    transform: scale(1.05);
    z-index: 3;
    box-shadow: var(--shadow-card);
  }
  .open {
    position: absolute;
    inset: 0;
    padding: 0;
    border: 0;
    border-radius: var(--r-md);
    background: none;
    cursor: pointer;
    overflow: hidden;
    text-align: left;
  }
  .open:focus-visible {
    outline-offset: -3px;
  }
  .open img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .open::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(0deg, rgba(0, 0, 0, 0.75), transparent 55%);
  }
  .label {
    position: absolute;
    left: var(--s3);
    right: var(--s3);
    bottom: var(--s4);
    z-index: 1;
    font-weight: 700;
    font-size: var(--fs-md);
    text-shadow: 0 1px 8px rgba(0, 0, 0, 0.8);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    display: block;
    font-weight: 500;
    color: var(--muted);
    font-size: var(--fs-xs);
  }
  .progress {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 1;
    height: 4px;
    background: rgba(255, 255, 255, 0.18);
    border-radius: 0 0 var(--r-md) var(--r-md);
    overflow: hidden;
    pointer-events: none;
  }
  .progress i {
    position: absolute;
    inset: 0 auto 0 0;
    background: linear-gradient(90deg, var(--accent-lo), var(--accent) 70%, var(--accent-hi));
    box-shadow: 0 -4px 10px color-mix(in srgb, var(--accent) 35%, transparent);
  }
  .progress i::after {
    content: "";
    position: absolute;
    inset: 0;
    background: repeating-radial-gradient(
      circle at 30% 50%,
      rgba(255, 255, 255, 0.18) 0 1px,
      transparent 1px 5px
    );
    mix-blend-mode: overlay;
  }
  .round {
    position: absolute;
    left: 50%;
    top: 50%;
    z-index: 2;
    width: 44px;
    height: 44px;
    margin: -22px 0 0 -22px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: var(--r-pill);
    background: var(--accent);
    color: var(--accent-ink);
    cursor: pointer;
    opacity: 0;
    transition: opacity var(--t-med) var(--ease);
  }
  .round :global(svg) {
    width: 20px;
    height: 20px;
  }
  .card:hover .round,
  .round:focus-visible {
    opacity: 1;
  }
  .remove {
    position: absolute;
    right: var(--s2);
    top: var(--s2);
    z-index: 2;
    width: 30px;
    height: 30px;
    background: rgba(0, 0, 0, 0.55);
    opacity: 0;
    transition: opacity var(--t-med) var(--ease);
  }
  .remove :global(svg) {
    width: 16px;
    height: 16px;
  }
  .card:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }

  /* Touch can't reveal on hover: Resume and Remove stay visible, and Remove grows to a finger's size. */
  @media (hover: none), (pointer: coarse) {
    .card:hover {
      transform: none;
      box-shadow: none;
    }
    .round,
    .remove {
      opacity: 1;
    }
    .remove {
      width: 36px;
      height: 36px;
      right: var(--s1);
      top: var(--s1);
    }
  }
  @media (max-width: 599px) {
    .card {
      width: 240px;
    }
  }
</style>
