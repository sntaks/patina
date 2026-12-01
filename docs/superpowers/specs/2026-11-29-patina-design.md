# Patina — Design

Date: 2026-11-29
Status: Draft, reviewed, awaiting owner approval

Note: playback uses the same third-party embed providers doba already uses. This is the owner's choice, for personal use only. Nothing is distributed.

## 1. Intent

Patina is a personal desktop app for browsing and watching movies and TV. It
takes the movie and TV part of the doba web app (`~/Projects/laravel/doba`) and
rebuilds it as a fast native desktop app, with a Netflix / BingeBox-style layout.
It has one user: the owner, on their own machine.

The name: patina is what slowly forms on metal over time, the way a binge habit
does. It's also a quiet nod to Rust. Repo, crate and binary are all `patina`.

## 2. Goals

- Netflix/BingeBox feel: a full-bleed hero, horizontal poster rows ("rails"), a
  details modal over the page, and a full-window player.
- Fast. Cached screens should appear instantly on reopen (under 100 ms to first
  paint of the home screen when the cache is warm). No full-page spinners.
  Images fade in over placeholders.
- Movies and TV only, using the same data and playback sources as doba: TMDB for
  metadata, plus the iframe embed providers.
- Fully standalone and local. No accounts, no server, no doba backend.

### v1 features

Core:
1. **Home**: hero carousel (*builder's call:* 6 slides from `trending/movie/day`,
   as in doba's `heroCarousel`. Movies/TV pages use `trending/{movie,tv}/day` for theirs), then rails: Continue Watching, Trending Today, Trending
   This Week, Popular, Top Rated, Now Playing (region KE, as in doba), TV
   Trending, TV Top Rated, On The Air, plus a few genre rails.
2. **Movies page** and **TV page**: their own hero and rails, plus genre filter chips.
3. **Search**: instant (debounced at 250 ms), searching movies and TV together, as a
   results grid.
4. **Details modal**: backdrop, title, year, rating, runtime/seasons, genres, overview,
   cast (top 10), a "More like this" rail. For TV, a season picker and an episode list
   with stills, names, runtimes and overviews.
5. **Player**: a full-window embed, a provider switcher (with doba's provider list),
   and back/Esc to leave.
6. **Continue Watching**: the last thing played per title (movie, or TV season and
   episode), shown first on Home, with a remove (×) on each card.
7. **My List (watchlist)**: add or remove from the card or the modal, with its own page.
8. **Settings**: TMDB token, default provider, provider order,
   auto-next countdown length, and a clear-cache button.

Extras (picked by the owner):
9. ~~**Hero trailer autoplay**~~: dropped in Task 15 (see §6.5). The hero shows the backdrop.
10. **Auto next episode**: in the TV player, a "Next episode" button is always
    visible. A countdown overlay ("Next episode in 10s · Cancel") appears when
    the episode ends (see §6.4 for how "ends" is worked out).
11. **Keyboard navigation**: arrow keys move focus within and between rails, Enter
    opens, Esc closes or goes back, `/` focuses search, `Space`/`Enter` on the hero
    plays.
12. **Popup and ad blocking**: embed players can't open new windows or move the
    app away from Patina.

## 3. Non-goals

- Accounts, profiles, cloud sync, export/import.
- Anything in doba that isn't movies or TV (audio, video ads, pricing, advertising
  pages, Livewire auth).
- Downloads, offline playback, casting, subtitles management (the providers
  handle subtitles).
- Mobile builds. v1 targets **Linux** (the owner's OS). The code should stay
  portable to Windows and macOS, but those builds aren't tested in v1.
- Auto-update or a distribution pipeline. v1 is built locally (`cargo tauri build`
  → `.deb` / AppImage).

## 4. Anti-goals (failure even if it "works")

- Visible spinners or blank screens when moving between cached screens.
- Ads or popups escaping the player into new windows or taking over the app.
- The TMDB token ending up in the repo, logs, or a crash report.
- A UI that looks like a generic dashboard or template instead of a cinema-first
  experience.

## 5. Approaches considered

| Approach | Trade-off | Verdict |
|---|---|---|
| **Tauri 2 + Svelte 5 UI, Rust core** | Webview hosts the embeds. Svelte ships very little JS and makes smooth UI quick to build. Rust owns data, caching and policy. | **Chosen** |
| Tauri 2 + Leptos (Rust/WASM UI) | All Rust, but slower builds, a thinner ecosystem for carousels and animation, harder to polish | Rejected: works against "fast, polished" |
| Tauri 2 + vanilla TypeScript | Lightest, but more hand-rolled state and component code to maintain | Rejected: little speed gain over Svelte |
| egui / iced / Slint (pure-native UI) | Can't host the iframe embed players, which kills playback | Ruled out |
| Talk to doba's Laravel backend | Needs an API to be built and hosted | Owner chose standalone |

## 6. Architecture

```
┌──────────────────────── Tauri 2 app (patina) ────────────────────────┐
│ Svelte 5 UI (webview)                                                │
│   routes: / · /movies · /tv · /search · /list · /settings · /watch   │
│   Details modal (overlay, URL-addressable), focus manager            │
│        │ invoke() typed commands            ▲ events (cache refresh) │
│ ───────┼────────────────────────────────────┼─────────────────────── │
│ Rust core                                                            │
│   tmdb::Client (reqwest, bearer token)                               │
│   cache::Store (SQLite: JSON responses + TTL, stale-while-revalidate)│
│   images: patina-img:// custom protocol → disk cache → TMDB CDN      │
│   library: watchlist + continue-watching (SQLite)                    │
│   providers: embed URL builder (port of doba config/streaming.php)   │
│   guard: new-window deny + navigation allowlist for the player       │
└──────────────────────────────────────────────────────────────────────┘
```

### 6.1 Rust core

- **Crates** (versions checked via context7/crates.io when the work is planned):
  `tauri` 2, `reqwest` (rustls), `tokio`, `serde`/`serde_json`, `rusqlite`
  (bundled) or `sqlx`-sqlite (builder's choice), `thiserror`, `tracing`.
- **TMDB client**: v3 endpoints with a v4 read-access bearer token, `language=en-US`.
  Endpoints match `TMDBService.php`: `trending/{movie,tv}/{day,week}`,
  `movie/popular|top_rated|now_playing(region=KE)`, `discover/{movie,tv}` (genre,
  origin country, sort), `genre/{movie,tv}/list`, `search/multi`,
  `movie/{id}` and `tv/{id}` with `append_to_response=external_ids,credits,videos,recommendations`,
  `tv/{id}/season/{n}`.
- **Response cache**: SQLite table `(key, json, fetched_at, ttl)`. TTLs match doba:
  trending 3 h, popular/on-the-air 6 h, now playing 12 h, top rated/genre/details 24 h,
  genre lists 7 days, season data 24 h. Uses **stale-while-revalidate**: the cached
  copy is returned straight away, and if it's expired, it's refetched in the
  background and a `cache:updated` event is emitted so the UI can swap in fresh data
  quietly. Rails on one screen are fetched concurrently.
- **Image cache**: a custom URI scheme `patina-img://{size}/{path}` fetches from
  `image.tmdb.org`, writes to `$CACHE_DIR/patina/img/`, and serves from disk after
  that. The cache is capped (default 1 GB, oldest-first eviction). Sizes: posters
  `w342` (rails) and `w500` (modal), backdrops `w1280` (hero) and `w780` (cards),
  stills `w300`.
- **Library** (SQLite, in the app data dir):
  - `watchlist(tmdb_id, media_type, title, poster_path, added_at)`
  - `continue_watching(tmdb_id, media_type, title, backdrop_path, season, episode, provider, progress REAL NULL, started_at, updated_at)`.
    `progress` is filled in only for providers that post progress events (§6.4).
    One row per title: playing a new episode replaces that title's row. Ordered by
    `updated_at` desc, max 20, the same as doba's localStorage logic.
- **Settings**: a JSON file in the app config dir holding default provider,
  provider order, auto-next seconds. *Builder's call:* the TMDB
  token goes in the OS keyring (the `keyring` crate, Secret Service on Linux).
  If no keyring is available, it goes in a `0600` file in the config dir instead.
  The token is never logged. First run shows an onboarding screen asking for it.
- *Builder's call:* `language=en-US` and region `KE` are constants in v1, not settings.
- **Providers**: a static table ported from `config/streaming.php` (vixsrc, vidfast,
  vidking, vidrock, vidsrc_mov, vidcore, vsembed), with the same path templates
  (`{id} {season} {episode} {s} {e}`) and default params. The accent colour param
  changes from doba's `ff6b1a` to Patina's accent. The builder unit-tests this.

### 6.2 UI (Svelte 5 + Vite, SvelteKit with `adapter-static`, SSR off, as in Tauri's template)

- **Layout**: a transparent top nav that turns solid when you scroll (logo · Home ·
  Movies · TV · My List · search icon that expands). Below it, the hero (about 80 vh,
  backdrop with a left and bottom gradient, title, meta, overview clamped to 3 lines,
  Play and More Info buttons, slide dots). Then the rails.
- **Rails**: horizontal scroll-snap, paged arrow buttons on hover, `content-visibility: auto`
  for rails off screen, lazy images with a blurred colour placeholder. Hovering a
  card (after 400 ms) scales it up and shows a mini panel: backdrop, Play, + List,
  rating, genres. Hovering also prefetches that title's details. Clicking opens
  the details modal. A "Top 10" rail shows big numerals, as the doba feed does
  for its first three.
- **Details modal**: a centred overlay, closed by Esc or clicking the backdrop, with
  its own URL (`?title=movie-603`) so Back closes it.
- **Player route** `/watch/{movie|tv}/{id}[/{s}/{e}]`: a full-window iframe, with a
  thin top bar that auto-hides (back · title · S/E · provider dropdown · Next episode).
- **Visual direction**: dark cinema look (near-black background, one warm accent),
  a type pairing with character (not a default system stack), and short eased
  motion (150–250 ms). The design pass runs through the `impeccable` /
  `frontend-design` skills in the build.
- **Keyboard**: a small spatial-focus manager (rail index × card index), visible
  focus ring, focus restored when the modal closes.

### 6.3 Player guard (popup/ad blocking)

*Builder's-call note: the Rust `on_new_window`/`on_navigation` hooks only cover a
webview's top-level document. They may not catch `window.open` from inside an
iframe. So the player must not depend on an iframe for protection.*

- **Primary: the player is a child webview.** It's created with Tauri 2
  multi-webview (`Window::add_child`), sits over the player area of the main
  window, and loads the provider's embed URL directly as its top-level document.
  Its `on_new_window` handler denies everything. Its `on_navigation` handler
  allows only the current provider's host (and the subdomains/CDNs found during
  the spike), and blocks everything else. The Svelte top bar (back, provider
  switcher, next episode) is a thin strip of the main webview above it.
  - Progress events: an `initialization_script` injected into the child webview
    listens for the provider's `postMessage` events and passes them to Rust
    through a narrowly scoped IPC command. The child webview has no other
    capabilities.
- **Secondary: a sandboxed iframe** (`sandbox="allow-scripts allow-same-origin allow-forms allow-presentation"`,
  no `allow-popups`/`allow-top-navigation`). This is a per-provider option, used
  only if the child-webview approach fails for that provider in the spike.
- **Fallback: "Open in browser"** (owner's decision). Every movie and episode has
  an "Open in browser" action that opens the embed URL in the system browser.
  If the spike shows the built-in player doesn't work on WebKitGTK, this becomes
  the main Play action and the rest of the app ships unchanged.

### 6.4 Auto next episode

The embeds give no reliable "ended" event, and doba doesn't listen for any. The
plan:
1. Listen for `window.message` from the iframe. Some providers (vidking/vidfast are
   reported to) post player progress events. If a provider sends parseable
   progress/ended events, use them, and also store progress % in
   `continue_watching`. Which providers do this gets checked in the spike.
2. Otherwise, fall back to a timer: when TMDB's episode `runtime` minus 2 minutes
   has passed since playback started, show the countdown overlay. The user can
   cancel it.
3. "Next episode" crosses into the next season (S1E10 → S2E1) and is hidden on the
   last episode.

### 6.5 Hero trailer (dropped in Task 15)

YouTube rejects embeds from the release build's `tauri://` origin (player Error 153),
so the trailer worked only in dev. The original design follows, for reference.

The trailer is the first `videos` entry where `site=YouTube` and `type=Trailer`.
It's embedded as `youtube-nocookie.com/embed/{key}?autoplay=1&mute=1&controls=0&loop=1`
after a 3 s dwell. It stops when the slide changes, the window loses focus, or the
setting is off.

## 6.6 Resource budget (owner requirement: light, low resource use)

Targets, measured as PSS plus swapped PSS (`Pss` + `SwapPss` from `smaps_rollup`)
summed across all Patina and WebKit processes on the owner's Linux machine. These are targets for v1, not guarantees. The embed
players' own memory use is outside our control.

| Metric | Target |
|---|---|
| Release binary / `.deb` | ≤ 15 MB |
| RAM while browsing (idle on Home, warm cache) | ≤ 400 MB total (raised from 250 MB in Task 15: release measured about 360 MB browsing on X11 and 315 MB idle on Wayland) |
| RAM after leaving the player | back to within 30 MB of the browsing figure |
| CPU when idle or window unfocused | ~0% (no timers, no polling, no animation) |
| Disk cache | images capped at 500 MB, responses at 50 MB, both oldest-first eviction |

How:
- Release profile: `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`,
  `opt-level = "s"` (changed from 3 in Task 15: 3 gave an 18.5 MB binary, "s" gives about 12 MB). Rust dependencies are trimmed to what's needed
  (`default-features = false` where possible, rustls rather than OpenSSL).
- Tokio runs with 2 worker threads. Outbound HTTP is capped at 8 concurrent requests.
  There's no background refresh loop: data refreshes only when a screen asks for it.
- The player's child webview is **destroyed** (not hidden) when you leave the
  player, so its memory is released. Only one player exists at a time.
- No hero trailer (dropped in Task 15: YouTube refuses embeds from the `tauri://` origin).
- The compiled ad content filter (about 100 MB) is loaded only while a player is open.
- WebKit uses the document-viewer cache model.
- Svelte: rails off screen use `content-visibility: auto`, and images use
  `loading="lazy"` / `decoding="async"` at the correct TMDB size (never `original`).
  Animations are CSS transform/opacity only. Carousel timers pause while the
  window isn't visible.
- No analytics, no telemetry, no tray process, nothing running after the window closes.
- The final verification step records measured values against this table.

## 7. Repo layout

```
patina/
  src-tauri/            Rust core (Cargo.toml, src/{main,tmdb,cache,images,library,providers,guard,settings}.rs)
  src/                  Svelte app (routes/, lib/components/, lib/api.ts typed invoke wrappers)
  docs/superpowers/specs/
  plans/                (gitignored, per owner's working rules)
```

## 8. Risks and what the spike checks first

1. **WebKitGTK playback on Linux.** Tauri on Linux uses WebKitGTK, and HLS/MP4 playback
   in the embeds needs GStreamer plugins (`gst-plugins-good`, `-bad`, `gst-libav`).
   **Milestone 1 is a hard gate and spike only:** a bare Tauri window that loads
   each provider's embed for one movie and one episode in a child webview with
   the guard on. For each provider it records whether it plays, which hosts it
   navigates to, and whether it posts progress messages. If none play, the owner
   has already decided: "Open in browser" becomes the main Play action (§6.3) and
   the build carries on.
2. Which providers need the iframe fallback instead of a child webview.
3. Which providers post progress events.
4. Whether YouTube embeds autoplay muted inside WebKitGTK.
5. TMDB rate limits (about 50 req/s). Concurrent rail fetches stay well under this.
   Cap concurrency at 8.

## 9. Testing (per the owner's rules: behaviour only, no presentation tests)

- Rust unit tests: provider URL building (every template and placeholder), cache
  TTL / stale-while-revalidate decisions, continue-watching upsert/order/cap of 20,
  next-episode calculation across a season boundary, navigation allowlist decisions.
- No UI snapshot or layout tests. Manual verification by running the app.

## 10. Left to the builder

- Exact crate versions, SQLite crate choice, and the Svelte component structure.
- Which genre rails appear on Home (doba's list is a reasonable default).
- Exact type pairing and accent colour, within the visual direction above.
- App icon, kept simple and generic, no third-party branding.
