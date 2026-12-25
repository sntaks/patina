<script module lang="ts">
  import { playerClose } from "$lib/api";

  // Tauri runs async commands concurrently, so player open/bounds/close are
  // chained to apply in call order (a late close must never kill a newer player).
  let queue: Promise<unknown> = Promise.resolve();
  function serial<T>(op: () => Promise<T>): Promise<T> {
    const run = queue.then(op);
    queue = run.catch(() => {});
    return run;
  }
  const closePlayer = () => serial(playerClose);
</script>

<script lang="ts">
  import { tick, untrack } from "svelte";
  import { page } from "$app/state";
  import { afterNavigate, beforeNavigate, goto, onNavigate } from "$app/navigation";
  import {
    continueList,
    continueUpsert,
    getDetails,
    getSeason,
    img,
    nextEpisode,
    onPlayerEnded,
    onPlayerReady,
    onPlayerProgress,
    openExternal,
    playerBounds,
    playerOpen,
    platformInfo,
    settingsGet,
    type Details,
    type Inset,
    type MediaKind,
    type PlayMode,
    type PlayRequest,
    type Settings,
  } from "$lib/api";
  import { errorMessage, toastError } from "$lib/stores/toast.svelte";
  import EpisodePanel from "$lib/components/EpisodePanel.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import NextCountdown from "$lib/components/NextCountdown.svelte";
  import PlayerBar from "$lib/components/PlayerBar.svelte";

  const BAR_H = 48;
  const STRIP_H = 96;
  const PANEL_W = 420;
  /** The fallback countdown starts this long before the listed runtime ends. */
  const FALLBACK_LEAD_S = 120;

  type Target = { media: MediaKind; id: number; season: number | null; episode: number | null };

  function parseSlug(slug: string): Target | null {
    const parts = slug.split("/");
    const nums = parts.slice(1).map((p) => (/^\d{1,9}$/.test(p) ? Number(p) : NaN));
    if (parts[0] === "movie" && nums.length === 1 && nums[0] > 0) {
      return { media: "movie", id: nums[0], season: null, episode: null };
    }
    if (parts[0] === "tv" && nums.length === 3 && nums[0] > 0 && nums[1] >= 0 && nums[2] > 0) {
      return { media: "tv", id: nums[0], season: nums[1], episode: nums[2] };
    }
    return null;
  }

  const epLabel = (s: number, e: number) => `S${s} · E${e}`;

  const slug = $derived(page.params.slug ?? "");
  const target = $derived(parseSlug(slug));

  let details = $state<Details | null>(null);
  let settings = $state<Settings | null>(null);
  /** "unavailable": this device's WebView can't run the in-app player (old Android WebViews). */
  let mode = $state<PlayMode | "unavailable" | null>(null);
  /** Session-only provider; switching never touches settings. */
  let provider = $state("");
  let next = $state<[number, number] | null>(null);
  let nextName = $state<string | null>(null);
  let opened = $state(false);
  /** The player is hidden until its provider page has loaded; Rust says when it shows. */
  let ready = $state(false);
  let openError = $state<string | null>(null);
  let barHidden = $state(false);
  let countdown = $state(false);
  let panelOpen = $state(false);
  let width = $state(typeof window === "undefined" ? 0 : window.innerWidth);
  /** System-bar insets on edge-to-edge Android (0 on desktop): the bar sits below the
   * status bar and the player ends above the navigation bar, so its controls stay reachable. */
  const safeTop = typeof document === "undefined" ? 0 : measureSafe("--safe-top");
  const safeBottom = typeof document === "undefined" ? 0 : measureSafe("--safe-bottom");
  const barH = BAR_H + safeTop;
  /** The episodes panel never outgrows a phone's width. */
  const panelW = $derived(Math.min(PANEL_W, width));

  function measureSafe(prop: "--safe-top" | "--safe-bottom"): number {
    const probe = document.createElement("div");
    probe.style.cssText = `position:fixed;visibility:hidden;padding-top:var(${prop})`;
    document.body.append(probe);
    const px = parseFloat(getComputedStyle(probe).paddingTop) || 0;
    probe.remove();
    return px;
  }

  const title = $derived(details?.card.title ?? "");
  const label = $derived(target?.season != null && target.episode != null ? epLabel(target.season, target.episode) : null);
  const current = $derived(
    target?.season != null && target.episode != null ? { season: target.season, episode: target.episode } : null,
  );
  /** Episodes panel availability: null for movies, so the bar hides its button. */
  const canPickEpisode = $derived(target?.media === "tv" && (details?.seasons.length ?? 0) > 0);
  const inset = $derived<Inset>({
    top: barHidden ? 0 : barH,
    bottom: (countdown ? STRIP_H : 0) + safeBottom,
    right: panelOpen ? panelW : 0,
    css_width: width,
  });

  // Back returns to the page that started playback; a direct load (or one
  // reached only via next-episode replaces) falls back to Home.
  let historyKnown = false;
  let hasHistory = false;
  afterNavigate((nav) => {
    if (historyKnown) return;
    historyKnown = true;
    hasHistory = nav.type !== "enter" && nav.from !== null && !nav.from.url.pathname.startsWith("/watch");
  });

  // The native player is a child webview over the window, so it must close before the next page shows,
  // but only for navigations that proceed: onNavigate runs after every cancel, and its promise holds the swap.
  // A full unload skips onNavigate, so close eagerly there.
  beforeNavigate((nav) => {
    if (nav.willUnload) void closePlayer();
  });
  onNavigate(() => closePlayer().catch(() => {}));

  let leaving = false;
  function leave() {
    if (leaving) return;
    leaving = true;
    void closePlayer();
    if (hasHistory) history.back();
    else void goto("/", { replaceState: true });
  }

  function goNext() {
    if (!target || !next) return;
    void goto(`/watch/tv/${target.id}/${next[0]}/${next[1]}`, { replaceState: true });
  }

  function pickEpisode(season: number, episode: number) {
    panelOpen = false;
    if (!target || (season === target.season && episode === target.episode)) return;
    void goto(`/watch/tv/${target.id}/${season}/${episode}`, { replaceState: true });
  }

  let panelEl = $state<HTMLElement>();

  /** Keyboard focus inside the panel goes back to the Episodes toggle when it closes. */
  function closePanel() {
    const hadFocus = panelEl?.contains(document.activeElement) ?? false;
    panelOpen = false;
    if (hadFocus) void tick().then(() => document.getElementById("episodes-toggle")?.focus());
  }

  /** Esc closes the episodes panel before it leaves the player. */
  function escape() {
    if (panelOpen) closePanel();
    else leave();
  }

  /** Swapped per session so the bar, the countdown and the provider select act on the live one. */
  let session: {
    switchProvider: (key: string) => void;
    toExternal: () => void;
    cancelCountdown: () => void;
  } | null = null;
  /** "Open in browser" sticks for the rest of this watch session, next episodes included. */
  let externalChosen = false;
  /** Bumped when a session starts or ends, so work from a previous session can tell it is stale. */
  let generation = 0;
  /** Bumped on every embedded open, so a slow open can't land after a newer one. */
  let openSeq = 0;

  $effect(() => {
    if (mode === "embedded" && opened) {
      const i = inset;
      void serial(() => playerBounds(i)).catch((e) => console.warn("player bounds", e));
    }
  });

  $effect(() => {
    const t = target;
    if (!t) return;
    return untrack(() => start(t));
  });

  function start(t: Target): () => void {
    const gen = ++generation;
    const alive = () => gen === generation;
    let seenProgress = false;
    let countdownDone = false;
    let ended = false;
    let fallback: ReturnType<typeof setTimeout> | undefined;
    let runtimeMin: Promise<number | null> = Promise.resolve(null);

    leaving = false;
    details = null;
    mode = null;
    next = null;
    nextName = null;
    opened = false;
    ready = false;
    openError = null;
    countdown = false;

    const request = (): PlayRequest => ({
      media: t.media,
      tmdb_id: t.id,
      imdb_id: t.media === "movie" ? (details?.imdb_id ?? null) : null,
      season: t.season,
      episode: t.episode,
      provider: provider || null,
    });

    const clearFallback = () => {
      clearTimeout(fallback);
      fallback = undefined;
    };

    function showCountdown() {
      if (!alive() || countdown || countdownDone || mode !== "embedded") return;
      if (t.media !== "tv" || !next || !settings || settings.auto_next_secs <= 0) return;
      clearFallback();
      countdown = true;
    }

    async function armFallback(openedAt: number, seq: number) {
      const minutes = await runtimeMin;
      if (!alive() || seq !== openSeq || seenProgress || !minutes) return;
      const delay = (minutes * 60 - FALLBACK_LEAD_S) * 1000 - (Date.now() - openedAt);
      if (delay > 0) fallback = setTimeout(showCountdown, delay);
    }

    async function openEmbedded() {
      const seq = ++openSeq;
      opened = false;
      ready = false;
      openError = null;
      seenProgress = false;
      countdownDone = false;
      ended = false;
      countdown = false;
      barHidden = false;
      clearFallback();
      const req = request();
      try {
        const right = panelOpen ? panelW : 0;
        await serial(() => playerOpen(req, { top: barH, bottom: safeBottom, right, css_width: width }));
      } catch (e) {
        if (alive() && seq === openSeq) openError = errorMessage(e);
        return;
      }
      if (!alive() || seq !== openSeq) return;
      opened = true;
      if (t.media === "tv") void armFallback(Date.now(), seq);
    }

    async function openInBrowser() {
      try {
        await openExternal(request());
      } catch (e) {
        if (alive()) toastError(e);
      }
    }

    const listeners = [
      onPlayerProgress(() => {
        if (!alive()) return;
        seenProgress = true;
        clearFallback();
      }),
      onPlayerReady(() => {
        if (alive()) ready = true;
      }),
      onPlayerEnded(() => {
        ended = true;
        showCountdown();
      }),
    ];

    session = {
      switchProvider(key) {
        if (!alive() || key === provider) return;
        provider = key;
        if (mode === "embedded") void openEmbedded();
      },
      toExternal() {
        if (!alive()) return;
        openSeq++;
        clearFallback();
        countdown = false;
        opened = false;
        ready = false;
        mode = "external";
        externalChosen = true;
        void closePlayer();
        void openInBrowser();
      },
      cancelCountdown() {
        countdownDone = true;
        countdown = false;
      },
    };

    void (async () => {
      const [d, s, platform] = await Promise.all([
        getDetails(t.media, t.id).catch((e) => {
          toastError(e);
          return null;
        }),
        settingsGet().catch((e) => {
          toastError(e);
          return null;
        }),
        platformInfo().catch(() => null),
      ]);
      if (!alive()) return;
      details = d;
      settings = s;
      if (!provider && s) provider = s.default_provider;

      if (t.media === "tv" && t.season != null && t.episode != null) {
        const ep = t.episode;
        runtimeMin = getSeason(t.id, t.season)
          .then((season) => season.episodes.find((x) => x.number === ep)?.runtime ?? d?.runtime ?? null)
          .catch(() => d?.runtime ?? null);
        nextEpisode(t.id, t.season, ep)
          .then(async (n) => {
            if (!alive()) return;
            next = n;
            if (!n) return;
            if (ended) showCountdown();
            const season = await getSeason(t.id, n[0]);
            if (alive()) nextName = season.episodes.find((x) => x.number === n[1])?.name ?? null;
          })
          .catch(() => {});
      }

      // Nothing plays in-app here, so don't list it in Continue Watching.
      const embeddedOk = platform?.embedded_playback ?? true;
      if (d && embeddedOk) {
        const now = Math.floor(Date.now() / 1000);
        // Reopening the same movie or episode keeps its saved progress.
        const prior = (await continueList().catch(() => [])).find(
          (c) => c.media === t.media && c.tmdb_id === t.id && c.season === t.season && c.episode === t.episode,
        );
        if (!alive()) return;
        await continueUpsert({
          tmdb_id: t.id,
          media: t.media,
          title: d.card.title,
          backdrop: d.card.backdrop,
          season: t.season,
          episode: t.episode,
          provider: provider || null,
          progress: prior?.progress ?? null,
          started_at: prior?.started_at ?? now,
          updated_at: now,
        }).catch(toastError);
        if (!alive()) return;
      }

      if (!embeddedOk && !externalChosen) {
        mode = "unavailable";
        return;
      }
      mode = externalChosen ? "external" : (s?.play_mode ?? "embedded");
      if (mode === "external") await openInBrowser();
      else await openEmbedded();
    })();

    return () => {
      generation++;
      clearFallback();
      for (const l of listeners) void l.then((u) => u());
      session = null;
      opened = false;
      ready = false;
      countdown = false;
      void closePlayer();
    };
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    if (document.activeElement instanceof HTMLSelectElement) return;
    escape();
  }
</script>

<svelte:window bind:innerWidth={width} onkeydown={onKey} />

<svelte:head><title>{title ? `${title} · Patina` : "Patina"}</title></svelte:head>

<main class="watch" style:padding-right={panelOpen ? `${panelW}px` : undefined}>
  {#if details?.card.backdrop}
    <img class="backdrop" src={img("w1280", details.card.backdrop)} alt="" />
  {/if}

  {#if !target}
    <div class="panel">
      <h1 class="title">Nothing to play here</h1>
      <p>This link doesn't point to a movie or an episode.</p>
      <button class="btn btn-quiet" type="button" onclick={leave}><Icon name="back" />Back</button>
    </div>
  {:else if mode === "unavailable"}
    <div class="panel">
      <p class="kicker">This device's WebView is too old for the in-app player</p>
      <h1 class="title">{title}</h1>
      {#if label}<p class="ep">{label}</p>{/if}
      <p>A WebView update may fix it. Your browser has no ad or popup blocking, so Patina won't open it unless you ask.</p>
      <div class="row">
        <button class="btn btn-quiet" type="button" onclick={() => session?.toExternal()}><Icon name="external" />Open in browser</button>
        <button class="btn btn-quiet" type="button" onclick={leave}><Icon name="back" />Back</button>
      </div>
    </div>
  {:else if mode === "external"}
    <div class="panel">
      <p class="kicker">Playing in your browser</p>
      <h1 class="title">{title}</h1>
      {#if label}<p class="ep">{label}</p>{/if}
      <div class="row">
        {#if next}
          <button class="btn btn-play" type="button" onclick={goNext}><Icon name="play" />Next episode</button>
        {/if}
        {#if canPickEpisode}
          <button
            id="episodes-toggle"
            class="btn btn-quiet"
            type="button"
            aria-expanded={panelOpen}
            onclick={() => (panelOpen = !panelOpen)}
          >
            <Icon name="episodes" />Episodes
          </button>
        {/if}
        <button class="btn btn-quiet" type="button" onclick={leave}><Icon name="back" />Back</button>
      </div>
    </div>
  {:else if mode === "embedded"}
    <PlayerBar
      {title}
      {label}
      providers={settings?.provider_order ?? []}
      {provider}
      hasNext={next !== null}
      armed={ready && !countdown}
      bind:hidden={barHidden}
      episodesOpen={canPickEpisode ? panelOpen : null}
      onback={leave}
      onesc={escape}
      onepisodes={() => (panelOpen = !panelOpen)}
      onprovider={(key) => session?.switchProvider(key)}
      onnext={goNext}
      onexternal={() => session?.toExternal()}
    />
    <div class="status" role="status">
      {#if openError}
        <p>{openError}</p>
        <p class="hint">Try another provider from the bar above.</p>
      {:else if !ready}
        <p>Loading the player…</p>
      {/if}
    </div>
    {#if countdown && next && settings}
      <NextCountdown
        secs={settings.auto_next_secs}
        label={epLabel(next[0], next[1])}
        name={nextName}
        onplay={goNext}
        oncancel={() => session?.cancelCountdown()}
      />
    {/if}
  {/if}

  {#if panelOpen && canPickEpisode && details && target && (mode === "embedded" || mode === "external")}
    <EpisodePanel
      id={target.id}
      {title}
      seasons={details.seasons}
      {current}
      top={mode === "embedded" ? barH : 0}
      bottom={mode === "embedded" && countdown ? STRIP_H : 0}
      width={panelW}
      onpick={pickEpisode}
      onclose={closePanel}
      bind:el={panelEl}
    />
  {/if}
</main>

<style>
  .watch {
    position: fixed;
    inset: 0;
    overflow: hidden;
    background: var(--bg);
    display: grid;
    place-items: center;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0.18;
  }
  .panel,
  .status {
    position: relative;
    max-width: 560px;
    padding: 0 var(--s5);
    text-align: center;
    display: grid;
    justify-items: center;
    gap: var(--s3);
  }
  .panel .title {
    font-size: var(--fs-xl);
  }
  .panel p,
  .status p {
    margin: 0;
    color: var(--muted);
  }
  .kicker {
    font-size: var(--fs-sm);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .panel .ep {
    color: var(--brass);
    font-weight: 700;
  }
  .row {
    margin-top: var(--s3);
    display: flex;
    gap: var(--s3);
  }
  .status .hint {
    color: var(--faint);
    font-size: var(--fs-sm);
  }
</style>
