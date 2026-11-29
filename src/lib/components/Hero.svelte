<script lang="ts">
  import { getDetails, img, settingsGet, type HeroItem } from "$lib/api";
  import { openDetails, play } from "$lib/browse";
  import { focusFirstRail } from "$lib/focus";
  import Icon from "./Icon.svelte";

  let { items }: { items: HeroItem[] } = $props();

  const ADVANCE_MS = 8000;
  const TRAILER_ADVANCE_MS = 30000;
  const TRAILER_DWELL_MS = 3000;
  const TRAILER_REVEAL_MS = 800;

  let index = $state(0);
  let hovered = $state(false);
  let hidden = $state(false);
  let blurred = $state(false);
  let inView = $state(true);
  let root: HTMLElement | undefined = $state();
  let trailerKey: string | null = $state(null);
  let trailerLoaded = $state(false);
  let trailerShown = $state(false);
  // Slide whose trailer the user dismissed by clicking its own dot.
  let dismissed = $state(-1);

  const paused = $derived(hovered || hidden || blurred);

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

  $effect(() => {
    if (!root) return;
    const io = new IntersectionObserver(([e]) => (inView = e.isIntersecting), { threshold: 0.25 });
    io.observe(root);
    return () => io.disconnect();
  });

  // One trailer at a time: any dependency change tears the iframe down before the next run.
  $effect(() => {
    const item = items[index];
    if (!item || hidden || blurred || !inView || dismissed === index) return;
    let live = true;
    const t = setTimeout(async () => {
      try {
        const settings = await settingsGet();
        if (!live || !settings.hero_trailer) return;
        const details = await getDetails(item.card.media, item.card.id);
        if (live && details.trailer_key) trailerKey = details.trailer_key;
      } catch {
        // No trailer on lookup failure: the backdrop stays.
      }
    }, TRAILER_DWELL_MS);
    return () => {
      live = false;
      clearTimeout(t);
      trailerKey = null;
      trailerLoaded = false;
      trailerShown = false;
    };
  });

  // Reveal only after YouTube's black/loading frame has passed.
  $effect(() => {
    if (!trailerLoaded) return;
    const t = setTimeout(() => (trailerShown = true), TRAILER_REVEAL_MS);
    return () => clearTimeout(t);
  });

  // Re-arms whenever the slide changes, so a manual pick restarts the window.
  // A playing trailer holds the carousel for 30 s instead of 8 s.
  $effect(() => {
    if (paused || items.length < 2) return;
    const t = setTimeout(
      () => (index = (index + 1) % items.length),
      trailerKey ? TRAILER_ADVANCE_MS : ADVANCE_MS
    );
    return () => clearTimeout(t);
  });

  // A dismissal only lasts for the slide it was made on, however the slide changes.
  $effect(() => {
    if (index !== dismissed) dismissed = -1;
  });

  function pick(i: number) {
    if (i === index) dismissed = i;
    index = i;
  }

  function actionsKey(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (focusFirstRail()) e.preventDefault();
  }

  function dotKey(e: KeyboardEvent, i: number) {
    const next = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : i;
    if (next === i || next < 0 || next >= items.length) return;
    e.preventDefault();
    pick(next);
    (e.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLElement>(".dot")[next]?.focus();
  }
</script>

<section
  class="hero"
  aria-roledescription="carousel"
  aria-label="Featured titles"
  bind:this={root}
  onpointerenter={() => (hovered = true)}
  onpointerleave={() => (hovered = false)}
>
  {#each items as item, i (item.card.media + item.card.id)}
    {@const c = item.card}
    <div class="slide" class:on={i === index} inert={i !== index} aria-hidden={i !== index}>
      {#if c.backdrop}
        <img class="bd" src={img("w1280", c.backdrop)} alt="" decoding="async" loading={i === 0 ? "eager" : "lazy"} />
      {/if}
      {#if i === index && trailerKey}
        <iframe
          class="trailer"
          class:shown={trailerShown}
          src="https://www.youtube-nocookie.com/embed/{trailerKey}?autoplay=1&mute=1&controls=0&loop=1&playlist={trailerKey}&modestbranding=1&rel=0&playsinline=1&disablekb=1"
          allow="autoplay; encrypted-media"
          title="Trailer"
          tabindex="-1"
          aria-hidden="true"
          onload={() => (trailerLoaded = true)}
        ></iframe>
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
          onclick={() => pick(i)}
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
    container-type: size;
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
  /* 16:9 box scaled to cover the slide, like object-fit: cover. */
  .trailer {
    position: absolute;
    left: 50%;
    top: 50%;
    width: max(100cqw, 100cqh * 16 / 9);
    height: max(100cqh, 100cqw * 9 / 16);
    transform: translate(-50%, -50%);
    border: 0;
    pointer-events: none;
    opacity: 0;
    /* 600ms: ambient reveal, same accepted exception as the slide crossfade. */
    transition: opacity 600ms var(--ease);
  }
  .trailer.shown {
    opacity: 1;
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
</style>
