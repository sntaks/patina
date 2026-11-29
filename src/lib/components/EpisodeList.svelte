<script lang="ts">
  import { getSeason, img, type ContinueEntry, type Season, type SeasonSummary } from "$lib/api";
  import { play } from "$lib/browse";
  import { formatRuntime } from "$lib/format";
  import { errorMessage } from "$lib/stores/toast.svelte";

  let {
    id,
    seasons,
    resume,
  }: { id: number; seasons: SeasonSummary[]; resume: ContinueEntry | undefined } = $props();

  // Real seasons first, Specials (season 0) last.
  const ordered = $derived([
    ...seasons.filter((s) => s.number >= 1).sort((a, b) => a.number - b.number),
    ...seasons.filter((s) => s.number === 0),
  ]);

  // Chosen once per mount: the modal remounts this list for every title.
  // svelte-ignore state_referenced_locally
  let current = $state(
    resume?.season != null && ordered.some((s) => s.number === resume.season)
      ? resume.season
      : (ordered[0]?.number ?? 1),
  );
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
    void load(current);
  });

  const isResume = (n: number, ep: number) => resume?.season === n && resume?.episode === ep;
</script>

<section class="eps">
  <div class="top">
    <h3>Episodes</h3>
    <select aria-label="Season" bind:value={current}>
      {#each ordered as s (s.number)}
        <option value={s.number}>{s.number === 0 ? "Specials" : `Season ${s.number}`}</option>
      {/each}
    </select>
  </div>

  {#if error}
    <div class="err" role="alert">
      <p>{error}</p>
      <button class="btn btn-quiet" onclick={() => load(current)}>Retry</button>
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
    {#each season.episodes as ep (ep.number)}
      <button
        class="ep"
        aria-label="Play episode {ep.number}: {ep.name}"
        aria-describedby={ep.overview ? `ep-${season.number}-${ep.number}` : undefined}
        onclick={() => play("tv", id, season!.number, ep.number)}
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
            {#if isResume(season.number, ep.number)}<span class="mark">Continue</span>{/if}
          </b>
          {#if ep.overview}<small id="ep-{season.number}-{ep.number}">{ep.overview}</small>{/if}
        </div>
        <span class="rt">{ep.runtime ? formatRuntime(ep.runtime) : ""}</span>
      </button>
    {/each}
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
</style>
