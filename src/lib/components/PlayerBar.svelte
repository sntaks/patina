<script lang="ts">
  import { onMount } from "svelte";
  import { onPlayerEvent } from "$lib/api";
  import { providerLabel } from "$lib/providers";
  import Icon from "./Icon.svelte";

  const HIDE_MS = 2500;
  const BAR_H = 48;
  /** The pointer must leave this much further than it entered before the bar stops being held. */
  const LEAVE_Y = BAR_H * 2;
  /** Hiding moves the player under a resting pointer; the synthetic move it triggers must not re-show the bar. */
  const SETTLE_MS = 600;

  let {
    title,
    label = null,
    providers,
    provider,
    hasNext,
    armed,
    hidden = $bindable(false),
    episodesOpen = null,
    onback,
    onesc = onback,
    onepisodes,
    onprovider,
    onnext,
    onexternal,
  }: {
    title: string;
    /** "S1 · E4" for episodes. */
    label?: string | null;
    providers: string[];
    provider: string;
    hasNext: boolean;
    /** Auto-hide runs only while the embedded player is open. */
    armed: boolean;
    hidden?: boolean;
    /** null hides the Episodes button (movies). */
    episodesOpen?: boolean | null;
    onback: () => void;
    /** Esc pressed inside the player; defaults to `onback`. */
    onesc?: () => void;
    onepisodes?: () => void;
    onprovider: (key: string) => void;
    onnext: () => void;
    onexternal: () => void;
  } = $props();

  let pointerInside = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let hiddenAt = 0;

  const holdOpen = $derived(!armed || pointerInside || episodesOpen === true);

  function schedule() {
    clearTimeout(timer);
    timer = undefined;
    if (holdOpen) return;
    timer = setTimeout(() => {
      hidden = true;
      hiddenAt = Date.now();
    }, HIDE_MS);
  }

  function activity() {
    if (hidden) hidden = false;
    schedule();
  }

  /** Main-window moves; the bar stays up while the pointer rests on it, with hysteresis at its edge. */
  function onMove(e: MouseEvent) {
    pointerInside = e.clientY <= (pointerInside ? LEAVE_Y : BAR_H);
    activity();
  }

  $effect(() => {
    if (holdOpen) hidden = false;
    schedule();
    return () => clearTimeout(timer);
  });

  onMount(() => {
    const unlisten = onPlayerEvent((e) => {
      if (e.patina === "active") {
        if (!hidden || Date.now() - hiddenAt > SETTLE_MS) activity();
      }
      else if (e.patina === "esc") onesc();
    });
    return () => void unlisten.then((u) => u());
  });
</script>

<svelte:window onmousemove={onMove} onmouseout={(e) => e.relatedTarget === null && (pointerInside = false)} />

<header class="bar" class:hidden>
  <button class="icon-btn" type="button" aria-label="Back" onclick={onback}><Icon name="back" /></button>
  <div class="what" class:episode={label !== null}>
    <span class="name">{title}</span>
    {#if label}<span class="ep">{label}</span>{/if}
  </div>
  <div class="actions">
    {#if providers.length > 0}
      <label class="sr-only" for="player-provider">Provider</label>
      <select
        id="player-provider"
        value={provider}
        onfocus={activity}
        onkeydown={activity}
        onchange={(e) => onprovider(e.currentTarget.value)}
      >
        {#each providers as key (key)}
          <option value={key}>{providerLabel(key)}</option>
        {/each}
      </select>
    {/if}
    {#if episodesOpen !== null}
      <button
        id="episodes-toggle"
        class="ext"
        class:on={episodesOpen}
        type="button"
        aria-expanded={episodesOpen}
        onclick={onepisodes}
      >
        <Icon name="episodes" /><span class="long">Episodes</span>
      </button>
    {/if}
    {#if hasNext}
      <button class="next" type="button" onclick={onnext}>Next<span class="long">&nbsp;episode</span></button>
    {/if}
    <button class="ext" type="button" onclick={onexternal}><Icon name="external" /><span class="long">Open in browser</span></button>
  </div>
</header>

<style>
  .bar {
    position: fixed;
    inset: 0 0 auto 0;
    z-index: 10;
    height: calc(48px + var(--safe-top));
    display: flex;
    align-items: center;
    gap: var(--s3);
    padding: var(--safe-top) var(--s4) 0 var(--s2);
    background: var(--bg);
    border-bottom: 1px solid var(--line);
    transition:
      transform var(--t-med) var(--ease),
      opacity var(--t-med) var(--ease);
  }
  .bar.hidden {
    transform: translateY(-100%);
    opacity: 0;
  }
  .what {
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: var(--s3);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 700;
  }
  .ep {
    flex: none;
    color: var(--brass);
    font-size: var(--fs-sm);
    font-weight: 700;
    letter-spacing: 0.04em;
  }
  .actions {
    margin-left: auto;
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--s2);
  }
  select,
  .next,
  .ext {
    height: 32px;
    border-radius: var(--r-sm);
    font-size: var(--fs-sm);
  }
  select {
    padding: 0 var(--s2);
    border: 1px solid var(--line);
    background: var(--surface);
  }
  select:focus-visible {
    border-color: var(--accent);
  }
  .next,
  .ext {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 var(--s3);
    border: 0;
    font-weight: 700;
    cursor: pointer;
    transition: background-color var(--t-fast) var(--ease);
  }
  .next {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .next:hover {
    background: var(--accent-hi);
  }
  .ext {
    background: var(--raise);
    color: var(--text);
  }
  .ext:hover {
    background: var(--raise-hi);
  }
  .ext.on {
    background: var(--accent-wash);
    color: var(--accent-hi);
  }
  .ext :global(svg) {
    width: 16px;
    height: 16px;
  }
  .next {
    gap: 0;
  }

  /* Phones: an episode's buttons only fit with short labels; screen readers still get the full ones. */
  @media (max-width: 599px) {
    .bar {
      gap: var(--s2);
      padding-right: var(--s2);
    }
    /* Next to an episode label the title would shrink to a letter or two. */
    .episode .name {
      display: none;
    }
    .episode {
      flex: none;
    }
    .actions {
      min-width: 0;
      flex: 0 1 auto;
    }
    select {
      min-width: 88px;
      flex: 0 1 auto;
    }
    .next,
    .ext {
      position: relative;
      flex: none;
    }
    .ext {
      width: 40px;
      padding: 0;
      justify-content: center;
    }
    .long {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
  }
</style>
