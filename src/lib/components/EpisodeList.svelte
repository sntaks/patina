<script lang="ts">
  import { tick } from "svelte";
  import { getSeason, img, type ContinueEntry, type Season, type SeasonSummary } from "$lib/api";
  import { play } from "$lib/browse";
  import { gridNav } from "$lib/focus";
  import { formatRelease, formatRuntime } from "$lib/format";
  import { errorMessage } from "$lib/stores/toast.svelte";

  let {
    id,
    seasons,
    resume,
    current = null,
    onpick,
    compact = false,
  }: {
    id: number;
    seasons: SeasonSummary[];
    resume: ContinueEntry | undefined;
    /** The episode playing now: opens on its season and marks it. */
    current?: { season: number; episode: number } | null;
    /** Replaces the default `play()` navigation when given. */
    onpick?: (season: number, episode: number) => void;
    compact?: boolean;
  } = $props();

  // Real seasons first, Specials (season 0) last.
  const ordered = $derived([
    ...seasons.filter((s) => s.number >= 1).sort((a, b) => a.number - b.number),
    ...seasons.filter((s) => s.number === 0),
  ]);

  // Chosen once per mount: the modal remounts this list for every title.
  // svelte-ignore state_referenced_locally
  let shown = $state(initialSeason(current?.season ?? resume?.season));

  function initialSeason(want: number | null | undefined): number {
    return want != null && ordered.some((s) => s.number === want) ? want : (ordered[0]?.number ?? 1);
  }
  let season = $state<Season | null>(null);
  let error = $state<string | null>(null);
  let run = 0;

  async function load(n: number) {
    const token = ++run;
    season = null;
    error = null;
    try {
      const s = await getSeason(id, n);
      if (token === run) season = s;
    } catch (e) {
      if (token === run) error = errorMessage(e);
    }
  }

  $effect(() => {
    void load(shown);
  });

  const isResume = (n: number, ep: number) => resume?.season === n && resume?.episode === ep;
  const isCurrent = (n: number, ep: number) => current?.season === n && current?.episode === ep;

  let list = $state<HTMLElement>();
  let revealed = false;
  // Once, when the playing episode's season first renders: bring it into view and focus it.
  $effect(() => {
    if (revealed || !season || !current || season.number !== current.season) return;
    revealed = true;
    void tick().then(() => {
      const el = list?.querySelector<HTMLElement>('[aria-current="true"]');
      el?.focus({ preventScroll: true });
      el?.scrollIntoView({ block: "center" });
    });
  });

  function pick(n: number, ep: number) {
    if (onpick) onpick(n, ep);
    else play("tv", id, n, ep);
  }
</script>

<section class="eps" class:compact bind:this={list}>
  <div class="top">
    <h3>Episodes</h3>
    <select aria-label="Season" bind:value={shown}>
      {#each ordered as s (s.number)}
        <option value={s.number}>{s.number === 0 ? "Specials" : `Season ${s.number}`}</option>
      {/each}
    </select>
  </div>

  {#if error}
    <div class="err" role="alert">
      <p>{error}</p>
      <button class="btn btn-quiet" onclick={() => load(shown)}>Retry</button>
    </div>
  {:else if !season}
    {#each { length: 4 } as _, i (i)}
      <div class="ep skel" aria-hidden="true">
        <span class="n"></span>
        <span class="still"></span>
        <div><span class="bar w40"></span><span class="bar"></span><span class="bar w70"></span></div>
        <span></span>
      </div>
    {/each}
  {:else}
    <div use:gridNav>
      {#each season.episodes as ep (ep.number)}
        <div>
          <button
            class="ep"
            data-nav
            aria-label="Play episode {ep.number}: {ep.name}"
            aria-describedby={ep.overview ? `ep-${season.number}-${ep.number}` : undefined}
            aria-current={isCurrent(season.number, ep.number) ? "true" : undefined}
            onclick={() => pick(season!.number, ep.number)}
          >
            <span class="n">{ep.number}</span>
            {#if ep.still}
              <img src={img("w300", ep.still)} alt="" loading="lazy" decoding="async" />
            {:else}
              <span class="still"></span>
            {/if}
            <div class="txt">
              <b>
                {ep.name}
                {#if isCurrent(season.number, ep.number)}<span class="mark">Now playing</span>
                {:else if isResume(season.number, ep.number)}<span class="mark">Continue</span>{/if}
              </b>
              {#if ep.air_date}<span class="aired">{formatRelease({ release_date: ep.air_date, year: null })}</span>{/if}
              {#if ep.overview}<small id="ep-{season.number}-{ep.number}">{ep.overview}</small>{/if}
            </div>
            <span class="rt">{ep.runtime ? formatRuntime(ep.runtime) : ""}</span>
          </button>
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .eps {
    padding: 0 40px 40px;
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin: 0 0 var(--s3);
  }
  h3 {
    margin: 0;
    font-size: 20px;
  }
  select {
    padding: 7px 10px;
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    background: var(--raise);
    font-size: var(--fs-md);
  }
  .ep {
    display: grid;
    grid-template-columns: 28px 150px 1fr auto;
    gap: var(--s4);
    align-items: center;
    width: 100%;
    padding: 14px var(--s3);
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: var(--r-md);
    background: none;
    text-align: left;
    cursor: pointer;
    transition: background-color var(--t-fast) var(--ease);
  }
  button.ep:hover {
    background: var(--raise);
  }
  button.ep[aria-current="true"] {
    background: var(--accent-wash);
  }
  .compact {
    padding: 0 var(--s3) var(--s4);
  }
  .compact .ep {
    grid-template-columns: 20px 112px 1fr;
    gap: var(--s3);
    padding: var(--s3) var(--s2);
  }
  .compact .n {
    font-size: var(--fs-md);
  }
  .compact img,
  .compact .still {
    width: 112px;
  }
  .compact .rt,
  .compact .skel > :last-child {
    display: none;
  }
  .compact h3 {
    font-size: var(--fs-md);
  }
  .n {
    color: var(--muted);
    font-size: 20px;
    text-align: center;
  }
  img,
  .still {
    display: block;
    width: 150px;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    border-radius: var(--r-sm);
    background: var(--raise);
  }
  .txt {
    min-width: 0;
  }
  b {
    display: flex;
    align-items: center;
    gap: var(--s2);
    font-weight: 600;
  }
  .mark {
    padding: 1px 8px;
    border-radius: var(--r-pill);
    background: var(--accent-wash);
    color: var(--accent-hi);
    font-size: var(--fs-xs);
    font-weight: 650;
  }
  .aired {
    display: block;
    margin-top: 2px;
    color: var(--faint);
    font-size: var(--fs-xs);
  }
  small {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    margin-top: var(--s1);
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .rt {
    color: var(--muted);
  }
  .skel .n {
    height: 20px;
  }
  .bar {
    display: block;
    height: 12px;
    margin-bottom: var(--s2);
    border-radius: var(--r-sm);
    background: var(--raise);
  }
  .w40 {
    width: 40%;
  }
  .w70 {
    width: 70%;
  }
  .err {
    padding: var(--s5) 0;
    color: var(--muted);
  }

  @media (max-width: 599px) {
    .eps {
      padding: 0 var(--s2) var(--s6);
    }
    .ep {
      grid-template-columns: 20px 112px 1fr auto;
      gap: var(--s3);
    }
    img,
    .still {
      width: 112px;
    }
  }
</style>
