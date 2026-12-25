<script lang="ts">
  import { untrack } from "svelte";
  import { page } from "$app/state";
  import { afterNavigate, goto } from "$app/navigation";
  import {
    continueList,
    getDetails,
    img,
    openExternal,
    watchlistAdd,
    watchlistContains,
    watchlistRemove,
    type ContinueEntry,
    type Details,
    type MediaKind,
  } from "$lib/api";
  import { play } from "$lib/browse";
  import { formatRelease, formatRuntime } from "$lib/format";
  import { errorMessage, toastError } from "$lib/stores/toast.svelte";
  import EpisodeList from "./EpisodeList.svelte";
  import Icon from "./Icon.svelte";
  import Rail from "./Rail.svelte";
  import Card from "./Card.svelte";

  const TITLE_RE = /^(movie|tv)-(\d+)$/;

  const ref = $derived.by(() => {
    const m = TITLE_RE.exec(page.url.searchParams.get("title") ?? "");
    return m ? { media: m[1] as MediaKind, id: Number(m[2]) } : null;
  });

  let dialog = $state<HTMLDialogElement>();
  let playBtn = $state<HTMLButtonElement>();

  // A remote starts on Play, not on Close (where showModal puts focus before the details load).
  $effect(() => {
    if (!playBtn || !dialog?.open || !document.documentElement.hasAttribute("data-remote")) return;
    const a = document.activeElement;
    if (a === dialog || a?.matches(".x")) playBtn.focus({ preventScroll: true });
  });
  let scroller = $state<HTMLElement>();

  let details = $state<Details | null>(null);
  let resumeEntry = $state<ContinueEntry | undefined>();
  let inList = $state(false);
  let error = $state<string | null>(null);
  let run = 0;

  // True when the title param appeared through in-app navigation, so history.back() returns to the page that opened it.
  let openedInApp = false;
  // Mounted late (after the token check), so the initial "enter" navigation is missed: a title already present now is a direct load.
  // svelte-ignore state_referenced_locally
  let tracking = ref !== null;
  let closing = false;
  let opener: HTMLElement | null = null;

  afterNavigate((nav) => {
    if (!ref) {
      tracking = false;
      openedInApp = false;
      return;
    }
    if (!tracking) {
      tracking = true;
      openedInApp = nav.type !== "enter";
    }
  });

  function close() {
    if (closing) return;
    closing = true;
    if (openedInApp) {
      history.back();
      return;
    }
    const url = new URL(page.url);
    url.searchParams.delete("title");
    void goto(url.pathname + url.search + url.hash, { replaceState: true, noScroll: true, keepFocus: true }).finally(() => {
      closing = false;
    });
  }

  $effect(() => {
    if (!dialog) return;
    if (ref && !dialog.open) {
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      dialog.showModal();
      document.documentElement.classList.add("details-open");
    } else if (!ref && dialog.open) {
      dialog.close();
      document.documentElement.classList.remove("details-open");
      closing = false;
      if (opener?.isConnected) opener.focus({ preventScroll: true });
      else {
        const fallback = document.querySelector<HTMLElement>("main") ?? document.body;
        if (!fallback.hasAttribute("tabindex")) fallback.setAttribute("tabindex", "-1");
        fallback.focus({ preventScroll: true });
      }
      opener = null;
    }
  });

  $effect(() => () => document.documentElement.classList.remove("details-open"));

  async function load(media: MediaKind, id: number) {
    const token = ++run;
    details = null;
    error = null;
    scroller?.scrollTo({ top: 0 });
    try {
      const [d, entries, listed] = await Promise.all([
        getDetails(media, id),
        continueList().catch(() => [] as ContinueEntry[]),
        watchlistContains(media, id).catch(() => false),
      ]);
      if (token !== run) return;
      resumeEntry = entries.find((e) => e.media === media && e.tmdb_id === id);
      inList = listed;
      details = d;
    } catch (e) {
      if (token === run) error = errorMessage(e);
    }
  }

  $effect(() => {
    const r = ref;
    if (r) untrack(() => void load(r.media, r.id));
    else run++;
  });

  const realSeasons = $derived(details?.seasons.filter((s) => s.number >= 1) ?? []);
  // First real season, else Specials; null when the title lists no seasons at all.
  const firstSeason = $derived(
    realSeasons.map((s) => s.number).sort((a, b) => a - b)[0] ?? details?.seasons[0]?.number ?? null,
  );

  const target = $derived.by(() => {
    if (!details) return null;
    if (details.card.media === "movie") return { season: null, episode: null };
    const season = resumeEntry?.season ?? firstSeason;
    return { season, episode: season == null ? null : (resumeEntry?.episode ?? 1) };
  });

  const canPlay = $derived(details?.card.media === "movie" || target?.season != null);

  const playLabel = $derived.by(() => {
    if (!details || !target) return "Play";
    if (details.card.media === "movie") return resumeEntry ? "Resume" : "Play";
    return `${resumeEntry ? "Resume" : "Play"} S${target.season} · E${target.episode}`;
  });

  const facts = $derived.by(() => {
    if (!details) return [];
    const rows: [string, string][] = [];
    if (details.cast.length) rows.push(["Cast", details.cast.slice(0, 5).map((c) => c.name).join(", ")]);
    if (details.genres.length) rows.push(["Genres", details.genres.join(", ")]);
    if (details.card.media === "movie" && details.runtime) rows.push(["Runtime", formatRuntime(details.runtime)]);
    if (details.card.media === "tv" && realSeasons.length) rows.push(["Seasons", String(realSeasons.length)]);
    return rows;
  });

  function playMain() {
    if (!details || !target) return;
    play(details.card.media, details.card.id, target.season, target.episode);
  }

  async function toggleList() {
    if (!details) return;
    const c = details.card;
    const token = run;
    const was = inList;
    inList = !was;
    try {
      if (was) await watchlistRemove(c.media, c.id);
      else await watchlistAdd(c);
    } catch (e) {
      if (token === run) inList = was;
      toastError(e);
    }
  }

  async function openBrowser() {
    if (!details || !target) return;
    const c = details.card;
    try {
      await openExternal({
        media: c.media,
        tmdb_id: c.id,
        imdb_id: c.media === "movie" ? details.imdb_id : null,
        season: target.season,
        episode: target.episode,
        provider: null,
      });
    } catch (e) {
      toastError(e);
    }
  }

  let downOnBackdrop = false;

  function backdropClick(e: MouseEvent) {
    if (e.target === dialog && downOnBackdrop) close();
    downOnBackdrop = false;
  }
</script>

<!-- Esc is handled by the dialog's cancel event; the click handler only serves the ::backdrop area. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialog}
  aria-label={details ? details.card.title : "Title details"}
  oncancel={(e) => {
    e.preventDefault();
    close();
  }}
  onpointerdown={(e) => (downOnBackdrop = e.target === dialog)}
  onclick={backdropClick}
  onclose={() => {
    if (ref) close();
  }}
>
  <button class="icon-btn x" aria-label="Close" onclick={close}><Icon name="close" /></button>
  <div class="scroll" bind:this={scroller}>
    {#if error}
      <div class="fail" role="alert">
        <p>{error}</p>
        <button class="btn btn-quiet" onclick={() => ref && load(ref.media, ref.id)}>Retry</button>
      </div>
    {:else if !details}
      <div class="head skel" aria-busy="true"></div>
      <div class="body" aria-hidden="true">
        <div><span class="bar"></span><span class="bar"></span><span class="bar w60"></span></div>
        <div><span class="bar w60"></span><span class="bar w40"></span></div>
      </div>
    {:else}
      {@const c = details.card}
      <div class="head">
        {#if c.backdrop}<img src={img("w1280", c.backdrop)} alt="" decoding="async" />{/if}
        <div class="copy">
          <h2 class="title">{c.title}</h2>
          <div class="meta">
            {#if c.rating > 0}<span class="score">★ {c.rating.toFixed(1)}</span>{/if}
            <!-- Movies show their release date here; TV dates live on each episode. -->
            {#if c.media === "movie" && formatRelease(c)}<span>{formatRelease(c)}</span>{/if}
            {#if c.media === "movie" && details.runtime}<span>{formatRuntime(details.runtime)}</span>{/if}
            {#if c.media === "tv" && realSeasons.length}
              <span>{realSeasons.length} {realSeasons.length === 1 ? "season" : "seasons"}</span>
            {/if}
            {#if details.genres.length}<span>{details.genres.join(", ")}</span>{/if}
          </div>
          <div class="actions">
            {#if canPlay}
              <button class="btn btn-play" bind:this={playBtn} onclick={playMain}><Icon name="play" />{playLabel}</button>
            {/if}
            <button class="btn btn-quiet" aria-pressed={inList} onclick={toggleList}>
              <Icon name={inList ? "check" : "plus"} />My List
            </button>
            <button class="btn btn-quiet" onclick={openBrowser}><Icon name="external" />Open in browser</button>
          </div>
        </div>
      </div>
      <div class="body">
        {#if details.overview}<p>{details.overview}</p>{:else}<span></span>{/if}
        {#if facts.length}
          <dl>
            {#each facts as [k, v] (k)}
              <div><dt>{k}</dt><dd>{v}</dd></div>
            {/each}
          </dl>
        {/if}
      </div>
      {#if c.media === "tv" && details.seasons.length}
        {#key c.id}
          <EpisodeList id={c.id} seasons={details.seasons} resume={resumeEntry} />
        {/key}
      {/if}
      {#if details.recommendations.length}
        <div class="more">
          <Rail title="More like this" count={details.recommendations.length}>
            {#each details.recommendations as rec (rec.id)}
              <Card card={rec} />
            {/each}
          </Rail>
        </div>
      {/if}
    {/if}
  </div>
</dialog>

<style>
  dialog {
    --head-h: calc(min(880px, 92vw) / 2);
    position: fixed;
    width: min(880px, 92vw);
    max-width: none;
    max-height: 90vh;
    padding: 0;
    border: 0;
    border-radius: var(--r-lg);
    background: linear-gradient(180deg, var(--panel-top) 0, var(--surface) var(--head-h)), var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
  }
  dialog[open] {
    animation: rise var(--t-med) var(--ease);
  }
  dialog::backdrop {
    background: var(--scrim);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  /* The page keeps its scrollbar gutter, so locking scroll never shifts it. */
  :global(html.details-open) {
    overflow: hidden;
  }
  .scroll {
    max-height: 90vh;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .x {
    position: absolute;
    top: var(--s3);
    right: var(--s3);
    z-index: 2;
    background: var(--scrim);
  }
  .head {
    position: relative;
    height: var(--head-h);
  }
  .head img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .head::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(0deg, var(--surface), transparent 65%);
  }
  .copy {
    position: absolute;
    left: 40px;
    right: 40px;
    bottom: 28px;
    z-index: 1;
  }
  .copy .title {
    max-width: 15ch;
    font-size: 52px;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s3);
    align-items: center;
    margin: var(--s3) 0 var(--s4);
    color: var(--muted);
    font-size: 14px;
  }
  .score {
    color: var(--brass);
    font-weight: 650;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s3);
  }
  .actions .btn[aria-pressed="true"] {
    color: var(--accent-hi);
  }
  .body {
    display: grid;
    grid-template-columns: 1.7fr 1fr;
    gap: 28px;
    padding: var(--s4) 40px 36px;
  }
  .body p {
    margin: 0;
    max-width: 65ch;
  }
  dl {
    display: grid;
    gap: var(--s3);
    margin: 0;
    color: var(--muted);
    font-size: 14px;
  }
  dt {
    color: var(--faint);
    font-size: var(--fs-xs);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  dd {
    margin: 2px 0 0;
    color: var(--text);
  }
  .more {
    --gutter: 40px;
    padding-bottom: 64px;
  }
  .fail {
    display: grid;
    justify-items: start;
    gap: var(--s4);
    padding: 96px 40px;
    color: var(--muted);
  }
  .fail p {
    margin: 0;
  }
  .skel {
    background: var(--raise);
  }
  .bar {
    display: block;
    height: 14px;
    margin-bottom: var(--s3);
    border-radius: var(--r-sm);
    background: var(--raise);
  }
  .w60 {
    width: 60%;
  }
  .w40 {
    width: 40%;
  }

  /* Phones: a full-screen sheet. The artwork keeps its 16:9 and the title and
     actions sit under it, within thumb reach, instead of over a short image. */
  @media (max-width: 599px) {
    dialog {
      --head-h: 56.25vw;
      inset: 0;
      width: 100%;
      height: 100vh;
      height: 100dvh;
      max-height: 100vh;
      max-height: 100dvh;
      margin: 0;
      border-radius: 0;
      box-shadow: none;
    }
    .scroll {
      max-height: 100vh;
      max-height: 100dvh;
      padding-bottom: var(--safe-bottom);
    }
    .x {
      top: calc(var(--safe-top) + var(--s2));
      right: var(--s2);
    }
    .scroll {
      overflow-x: hidden;
      scrollbar-width: none;
    }
    /* The head grows with the copy; only the artwork keeps the 16:9 height. */
    .head {
      height: auto;
    }
    .head img {
      height: var(--head-h);
    }
    .head::after {
      bottom: auto;
      height: var(--head-h);
      background:
        linear-gradient(180deg, rgba(0, 0, 0, 0.5), transparent calc(var(--safe-top) + 48px)),
        linear-gradient(0deg, var(--surface), transparent 45%);
    }
    .copy {
      position: relative;
      inset: auto;
      padding: 0 var(--gutter);
      margin-top: calc(var(--s6) * -1);
    }
    .copy .title {
      max-width: none;
      font-size: 34px;
    }
    .actions > :global(.btn) {
      flex: 1 1 auto;
      padding-inline: var(--s4);
    }
    .body {
      grid-template-columns: 1fr;
      gap: var(--s5);
      padding: var(--s5) var(--gutter) var(--s6);
    }
    .more {
      --gutter: 16px;
    }
    .fail {
      padding: 64px var(--gutter);
    }
  }
</style>
