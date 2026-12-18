<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import {
    continueList,
    getGenres,
    getHero,
    getLayout,
    getRail,
    isAppError,
    onCacheUpdated,
    type ContinueEntry,
    type HeroItem,
    type MediaKind,
    type Page,
    type Rail as RailData,
    type RailKey,
  } from "$lib/api";
  import { toastError } from "$lib/stores/toast.svelte";
  import Card from "./Card.svelte";
  import ContinueCard from "./ContinueCard.svelte";
  import Hero from "./Hero.svelte";
  import Icon from "./Icon.svelte";
  import PagedGrid from "./PagedGrid.svelte";
  import { railsGroup } from "$lib/focus";
  import Rail from "./Rail.svelte";

  let { page, media }: { page: Page; media: MediaKind | null } = $props();

  const SKELETON_COUNT = 10;
  const ERROR = "error";

  const id = (key: RailKey) => JSON.stringify(key);
  const isRanked = (key: RailKey) => key.kind === "trending_day" || key.kind === "trending_week";

  /**
   * Whether a `cache:updated` key belongs to a rail. The Rust side emits the TMDB cache
   * key (`tmdb:{path}?{sorted query}`, see `get_json` in tmdb.rs), not `RailKey::cache_key`.
   * Rebuilding the full query is impractical, so match on the request path, and for a
   * genre rail on its `with_genres` param too.
   */
  function matches(key: RailKey, cacheKey: string): boolean {
    const path = tmdbPath(key);
    if (!path || !cacheKey.startsWith(`tmdb:${path}?`)) return false;
    // Params are sorted, so `with_genres` is the last one of a discover request.
    return key.kind !== "genre" || cacheKey.endsWith(`with_genres=${key.args[1]}`);
  }

  function tmdbPath(key: RailKey): string | null {
    switch (key.kind) {
      case "continue_watching":
        return null;
      case "trending_day":
        return `/trending/${key.args}/day`;
      case "trending_week":
        return `/trending/${key.args}/week`;
      case "popular":
        return `/${key.args}/popular`;
      case "top_rated":
        return `/${key.args}/top_rated`;
      case "now_playing":
        return "/movie/now_playing";
      case "on_the_air":
        return "/tv/on_the_air";
      case "genre":
        return `/discover/${key.args[0]}`;
      case "recommendations":
        return `/${key.args[0]}/${key.args[1]}/recommendations`;
    }
  }

  let keys = $state<RailKey[]>([]);
  let layoutLoaded = $state(false);
  let layoutFailed = $state(false);
  let hero = $state<HeroItem[] | null>(null);
  let heroPending = $state(true);
  let rails = $state<Record<string, RailData | typeof ERROR>>({});
  let continues = $state<ContinueEntry[] | null>(null);

  let genres = $state<[number, string][]>([]);
  /** A paged grid shown in place of the rails: a genre chip, or a rail's "See all". */
  let view = $state<{ key: RailKey; title: string } | null>(null);
  const genreId = $derived(view?.key.kind === "genre" ? view.key.args[1] : null);
  /** The rail "See all" came from, so Back can return to it. */
  let origin: string | null = null;
  let main = $state<HTMLElement>();
  let viewHead = $state<HTMLElement>();

  let run = 0;
  let toasted = false;
  let firstError = $state<unknown>(null);

  function fail(e: unknown) {
    if (toasted) return;
    firstError = e;
    toasted = true;
    toastError(e);
  }

  const railKeys = $derived(keys.filter((k) => k.kind !== "continue_watching"));
  const everythingFailed = $derived(
    layoutFailed || (layoutLoaded && railKeys.length > 0 && railKeys.every((k) => rails[id(k)] === ERROR)),
  );

  const noToken = $derived(isAppError(firstError) && firstError.kind === "no_token");
  const hasContinueKey = $derived(keys.some((k) => k.kind === "continue_watching"));
  const nothingToShow = $derived(
    layoutLoaded &&
      !everythingFailed &&
      !heroPending &&
      !(hero && hero.length > 0) &&
      railKeys.every((k) => {
        const r = rails[id(k)];
        return r !== undefined && (r === ERROR || r.items.length === 0);
      }) &&
      (!hasContinueKey || (continues !== null && continues.length === 0)),
  );

  function load() {
    const mine = ++run;
    toasted = false;
    firstError = null;
    keys = [];
    layoutLoaded = false;
    layoutFailed = false;
    hero = null;
    heroPending = true;
    rails = {};
    continues = null;

    getHero(media ?? "movie")
      .then((h) => mine === run && (hero = h))
      .catch(fail)
      .finally(() => mine === run && (heroPending = false));

    getLayout(page)
      .then((layout) => {
        if (mine !== run) return;
        keys = layout;
        layoutLoaded = true;
        for (const key of layout) {
          if (key.kind === "continue_watching") {
            continueList()
              .then((c) => mine === run && (continues = c))
              .catch((e) => {
                if (mine !== run) return;
                continues = [];
                fail(e);
              });
          } else {
            getRail(key)
              .then((r) => mine === run && (rails[id(key)] = r))
              .catch((e) => {
                if (mine !== run) return;
                rails[id(key)] = ERROR;
                fail(e);
              });
          }
        }
      })
      .catch((e) => {
        if (mine !== run) return;
        layoutFailed = true;
        fail(e);
      });
  }

  function refetch(cacheKey: string) {
    const mine = run;
    for (const key of railKeys) {
      if (!matches(key, cacheKey)) continue;
      getRail(key)
        .then((r) => mine === run && (rails[id(key)] = r))
        .catch(() => {});
    }
  }

  function pickGenre(gid: number | null) {
    origin = null;
    const name = genres.find(([g]) => g === gid)?.[1];
    view = gid !== null && media && name ? { key: { kind: "genre", args: [media, gid] }, title: name } : null;
  }

  async function seeAll(key: RailKey, title: string) {
    // On Movies and TV a genre rail is the same list as its chip.
    if (key.kind === "genre" && genres.some(([g]) => g === key.args[1])) pickGenre(key.args[1]);
    else view = { key, title };
    origin = id(key);
    await tick();
    viewHead?.scrollIntoView({ block: "start" });
    viewHead?.querySelector<HTMLElement>("button")?.focus({ preventScroll: true });
  }

  async function back() {
    const from = origin;
    view = null;
    origin = null;
    await tick();
    const rail = from ? main?.querySelector<HTMLElement>(`[data-rail="${CSS.escape(from)}"]`) : null;
    if (rail) {
      rail.scrollIntoView({ block: "start" });
      rail.querySelector<HTMLElement>("[data-see-all]")?.focus({ preventScroll: true });
    }
  }

  // Reload when the route's page or media changes.
  $effect(() => {
    void page;
    const m = media;
    untrack(() => {
      load();
      genres = [];
      view = null;
      origin = null;
      if (m) {
        getGenres(m)
          .then((g) => media === m && (genres = g))
          .catch(() => {});
      }
    });
  });

  onMount(() => {
    let off: (() => void) | undefined;
    let gone = false;
    onCacheUpdated(refetch)
      .then((u) => (gone ? u() : (off = u)))
      .catch(() => {});
    return () => {
      gone = true;
      run++;
      off?.();
    };
  });
</script>

{#if everythingFailed || nothingToShow}
  <main class="empty">
    {#if noToken}
      <p>Add your TMDB token in <a class="link" href="/settings">Settings</a>.</p>
    {:else}
      <p>
        {everythingFailed
          ? "Couldn't load titles. Check your connection, then try again."
          : "Nothing to show right now."}
      </p>
      <button class="btn btn-play" onclick={load}>Retry</button>
    {/if}
  </main>
{:else}
  {#if hero && hero.length > 0}
    <Hero items={hero} />
  {:else if heroPending}
    <div class="hero-skel" aria-hidden="true"></div>
  {:else}
    <div class="nav-gap"></div>
  {/if}

  <main class:overlap={hero && hero.length > 0} bind:this={main} use:railsGroup>
    {#if media && genres.length > 0}
      <div class="chips" role="group" aria-label="Genres">
        <button class="chip" aria-pressed={view === null} onclick={() => pickGenre(null)}>All</button>
        {#each genres as [gid, name] (gid)}
          <button class="chip" aria-pressed={genreId === gid} onclick={() => pickGenre(gid)}>{name}</button>
        {/each}
      </div>
    {/if}

    {#if view}
      <div class="view-head" bind:this={viewHead}>
        <button class="back" onclick={back}><Icon name="back" />Back</button>
        <h2>{view.title}</h2>
      </div>
      {#key id(view.key)}
        <PagedGrid railKey={view.key} />
      {/key}
    {:else}
      {#each keys as key (id(key))}
        {#if key.kind === "continue_watching"}
          {#if continues === null}
            <Rail title="Continue Watching" count={0}>
              {#each { length: 4 } as _, i (i)}<div class="skel wide"></div>{/each}
            </Rail>
          {:else if continues.length > 0}
            <Rail title="Continue Watching" count={continues.length}>
              {#each continues as entry (entry.media + entry.tmdb_id)}
                <ContinueCard
                  {entry}
                  onremoved={() =>
                    (continues = continues?.filter((c) => !(c.media === entry.media && c.tmdb_id === entry.tmdb_id)) ?? null)}
                />
              {/each}
            </Rail>
          {/if}
        {:else}
          {@const r = rails[id(key)]}
          {#if r === undefined}
            <Rail count={0}>
              {#each { length: SKELETON_COUNT } as _, i (i)}
                <div class="skel" class:poster={!isRanked(key)} class:ranked={isRanked(key)}></div>
              {/each}
            </Rail>
          {:else if r !== ERROR && r.items.length > 0}
            <div data-rail={id(key)}>
              <Rail title={r.title} count={r.items.length} onseeall={() => seeAll(key, r.title)}>
                {#each r.items as card (card.media + card.id)}<Card {card} />{/each}
              </Rail>
            </div>
          {/if}
        {/if}
      {/each}
    {/if}
  </main>
{/if}

<style>
  .hero-skel {
    height: min(82vh, 780px);
    min-height: 520px;
    background: var(--surface);
  }
  .nav-gap {
    height: var(--nav-h);
  }
  main {
    position: relative;
    z-index: 5;
    padding-bottom: var(--s8);
  }
  main.overlap {
    margin-top: -6vh;
  }
  .empty {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--s4);
    color: var(--muted);
    text-align: center;
  }
  .empty p {
    margin: 0;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    padding: 0 var(--gutter) var(--s5);
  }
  .chip {
    height: 34px;
    padding: 0 var(--s4);
    border: 1px solid var(--line);
    border-radius: var(--r-pill);
    background: var(--surface);
    color: var(--muted);
    font-size: var(--fs-sm);
    cursor: pointer;
    transition:
      background-color var(--t-fast) var(--ease),
      color var(--t-fast) var(--ease);
  }
  .chip:hover {
    color: var(--text);
    background: var(--raise);
  }
  .chip[aria-pressed="true"] {
    background: var(--accent-wash);
    border-color: var(--accent-lo);
    color: var(--accent-hi);
  }
  [data-rail] {
    scroll-margin-top: calc(var(--nav-h) + var(--s4));
  }
  .view-head {
    display: flex;
    align-items: center;
    gap: var(--s4);
    padding: 0 var(--gutter) var(--s5);
    scroll-margin-top: calc(var(--nav-h) + var(--s4));
  }
  .view-head h2 {
    margin: 0;
    font-size: var(--fs-lg);
    font-weight: 700;
    color: var(--brass);
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: var(--s1);
    height: 34px;
    padding: 0 var(--s4) 0 var(--s2);
    border: 1px solid var(--line);
    border-radius: var(--r-pill);
    background: var(--surface);
    color: var(--text);
    font-size: var(--fs-sm);
    cursor: pointer;
    transition: background-color var(--t-fast) var(--ease);
  }
  .back:hover {
    background: var(--raise);
  }
  .back :global(svg) {
    width: 16px;
    height: 16px;
  }
  .skel {
    flex: 0 0 auto;
    border-radius: var(--r-md);
    background: var(--surface);
    animation: pulse 1.4s ease-in-out infinite alternate;
  }
  .skel.poster {
    width: 168px;
    aspect-ratio: 2 / 3;
  }
  .skel.wide {
    width: 300px;
    aspect-ratio: 16 / 9;
  }
  /* Approximates a one-digit numeral (about 84px) less the 26px overlap, then the 146px poster. */
  .skel.ranked {
    width: 146px;
    margin-left: 58px;
    aspect-ratio: 2 / 3;
  }
  .link {
    color: var(--accent-hi);
    text-decoration: underline;
  }
  @keyframes pulse {
    to {
      opacity: 0.55;
    }
  }

  @media (max-width: 599px) {
    .hero-skel {
      height: min(74vh, 600px);
      min-height: 460px;
    }
    main.overlap {
      margin-top: 0;
    }
    /* One swipeable row of genres instead of four wrapped lines. */
    .chips {
      flex-wrap: nowrap;
      overflow-x: auto;
      overflow-y: hidden;
      scrollbar-width: none;
      overscroll-behavior-x: contain;
    }
    .chips::-webkit-scrollbar {
      display: none;
    }
    .chip {
      flex: 0 0 auto;
      height: 38px;
    }
    .back {
      height: 38px;
    }
    .skel.poster {
      width: 116px;
    }
    .skel.wide {
      width: 240px;
    }
    .skel.ranked {
      width: 104px;
      margin-left: 40px;
    }
  }
</style>
