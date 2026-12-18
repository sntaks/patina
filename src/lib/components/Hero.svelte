<script lang="ts">
  import { img, type HeroItem } from "$lib/api";
  import { openDetails, play } from "$lib/browse";
  import { focusFirstRail } from "$lib/focus";
  import Icon from "./Icon.svelte";

  let { items }: { items: HeroItem[] } = $props();

  const ADVANCE_MS = 8000;

  let index = $state(0);
  let hovered = $state(false);
  let hidden = $state(false);
  let blurred = $state(false);
  let offscreen = $state(false);
  let root = $state<HTMLElement>();

  const paused = $derived(hovered || hidden || blurred || offscreen);

  // No full-bleed crossfades while the user is scrolling the rails or a grid below.
  $effect(() => {
    if (!root) return;
    const io = new IntersectionObserver(([e]) => (offscreen = !e.isIntersecting));
    io.observe(root);
    return () => io.disconnect();
  });

  $effect(() => {
    const sync = () => {
      hidden = document.hidden;
      blurred = !document.hasFocus();
    };
    const onBlur = () => (blurred = true);
    const onFocus = () => (blurred = false);
    sync();
    document.addEventListener("visibilitychange", sync);
    window.addEventListener("blur", onBlur);
    window.addEventListener("focus", onFocus);
    return () => {
      document.removeEventListener("visibilitychange", sync);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("focus", onFocus);
    };
  });

  // Re-arms whenever the slide changes, so a manual pick restarts the 8 s window.
  $effect(() => {
    if (paused || items.length < 2) return;
    const t = setTimeout(() => (index = (index + 1) % items.length), ADVANCE_MS);
    return () => clearTimeout(t);
  });

  function actionsKey(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (focusFirstRail()) e.preventDefault();
  }

  function dotKey(e: KeyboardEvent, i: number) {
    const next = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : i;
    if (next === i || next < 0 || next >= items.length) return;
    e.preventDefault();
    index = next;
    (e.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLElement>(".dot")[next]?.focus();
  }
</script>

<section
  class="hero"
  bind:this={root}
  aria-roledescription="carousel"
  aria-label="Featured titles"
  onpointerenter={() => (hovered = true)}
  onpointerleave={() => (hovered = false)}
>
  {#each items as item, i (item.card.media + item.card.id)}
    {@const c = item.card}
    <div class="slide" class:on={i === index} inert={i !== index} aria-hidden={i !== index}>
      {#if c.backdrop}
        <img class="bd" src={img("w1280", c.backdrop)} alt="" decoding="async" loading={i === 0 ? "eager" : "lazy"} />
      {/if}
      <div class="copy">
        {#if item.logo}
          <img class="logo" src={img("w500", item.logo)} alt={c.title} decoding="async" />
        {:else}
          <h1 class="title name">{c.title}</h1>
        {/if}
        <div class="meta">
          {#if c.rating > 0}<span class="score">★ {c.rating.toFixed(1)}</span>{/if}
          {#if c.year}<span>{c.year}</span>{/if}
          <span class="tag">{c.media === "movie" ? "Movie" : "TV"}</span>
        </div>
        <p class="overview">{item.overview}</p>
        <div class="actions" role="presentation" onkeydown={actionsKey}>
          <button class="btn btn-play" data-hero-play onclick={() => play(c.media, c.id)}>
            <Icon name="play" />Play
          </button>
          <button class="btn btn-quiet" onclick={() => openDetails(c.media, c.id)}>
            <Icon name="info" />More Info
          </button>
        </div>
      </div>
    </div>
  {/each}
  {#if items.length > 1}
    <div class="dots">
      {#each items as item, i (item.card.media + item.card.id)}
        <button
          class="dot"
          class:on={i === index}
          aria-label="Show {item.card.title}"
          aria-current={i === index}
          onclick={() => (index = i)}
          onkeydown={(e) => dotKey(e, i)}
        ></button>
      {/each}
    </div>
  {/if}
</section>

<style>
  .hero {
    position: relative;
    height: min(82vh, 780px);
    min-height: 520px;
    overflow: hidden;
  }
  .slide {
    position: absolute;
    inset: 0;
    opacity: 0;
    /* 600ms: ambient image crossfade, not interaction feedback, so it sits outside the 150-250ms motion tokens. */
    transition: opacity 600ms var(--ease);
    pointer-events: none;
  }
  .slide.on {
    opacity: 1;
    pointer-events: auto;
  }
  .bd {
    position: absolute;
    /* Stop 2px short of the bottom so the image's anti-aliased edge never shows past the solid scrim. */
    inset: 0 0 2px 0;
    width: 100%;
    height: calc(100% - 2px);
    object-fit: cover;
    object-position: center 20%;
  }
  .slide::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: 1;
    background:
      linear-gradient(0deg, var(--bg) 0%, var(--bg) 4%, transparent 40%),
      linear-gradient(
        90deg,
        color-mix(in srgb, var(--bg) 92%, transparent) 0%,
        color-mix(in srgb, var(--bg) 78%, transparent) 26%,
        color-mix(in srgb, var(--bg) 35%, transparent) 50%,
        transparent 72%
      ),
      linear-gradient(90deg, var(--hero-tint), transparent 60%);
  }
  .copy {
    position: absolute;
    z-index: 2;
    left: var(--gutter);
    bottom: 19%;
    width: min(520px, 44vw);
  }
  .logo {
    display: block;
    max-width: 420px;
    max-height: 150px;
    margin-bottom: 22px;
    filter: drop-shadow(0 6px 20px rgba(0, 0, 0, 0.5));
  }
  .name {
    font-size: var(--fs-display);
    margin-bottom: 22px;
  }
  .meta {
    display: flex;
    gap: var(--s3);
    align-items: center;
    margin: 6px 0 14px;
    color: var(--muted);
    font-size: 14px;
  }
  .score {
    color: var(--brass);
    font-weight: 650;
  }
  .tag {
    border: 1px solid var(--line);
    border-radius: 4px;
    padding: 0 6px;
    font-size: var(--fs-xs);
  }
  .overview {
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
    max-width: 62ch;
    margin: 0 0 22px;
    text-shadow: 0 1px 12px rgba(0, 0, 0, 0.6);
  }
  .actions {
    display: flex;
    gap: var(--s3);
  }
  .dots {
    position: absolute;
    z-index: 3;
    right: var(--gutter);
    bottom: 18%;
    display: flex;
    gap: 6px;
  }
  /* Tall hit area around a 3px bar. */
  .dot {
    width: 18px;
    height: 16px;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
    position: relative;
    transition: width var(--t-med) var(--ease);
  }
  .dot::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    top: 6px;
    height: 3px;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.3);
  }
  .dot.on {
    width: 28px;
  }
  .dot.on::after {
    background: var(--text);
  }

  /* Phones: copy spans the width over a bottom scrim; the dots sit under the buttons. */
  @media (max-width: 599px) {
    .hero {
      height: min(74vh, 600px);
      min-height: 460px;
    }
    .bd {
      object-position: center top;
    }
    .slide::before {
      background:
        linear-gradient(0deg, var(--bg) 0%, var(--bg) 6%, color-mix(in srgb, var(--bg) 70%, transparent) 42%, transparent 72%),
        linear-gradient(0deg, var(--hero-tint), transparent 55%);
    }
    .copy {
      left: var(--gutter);
      right: var(--gutter);
      bottom: 64px;
      width: auto;
    }
    .logo {
      max-width: min(78%, 300px);
      max-height: 92px;
      margin-bottom: var(--s3);
    }
    .name {
      margin-bottom: var(--s3);
    }
    .meta {
      margin: 0 0 var(--s2);
      font-size: var(--fs-sm);
    }
    .overview {
      -webkit-line-clamp: 2;
      line-clamp: 2;
      margin-bottom: var(--s4);
      font-size: 14px;
    }
    .actions > :global(*) {
      flex: 1;
      padding-inline: var(--s3);
      white-space: nowrap;
    }
    .dots {
      top: calc(var(--nav-h) + var(--s3));
      bottom: auto;
    }
  }
</style>
