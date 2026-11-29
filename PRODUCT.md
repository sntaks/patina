# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(A Tauri 2 desktop app whose UI is a SvelteKit web view; Linux first.)

## Users

One person: the owner, watching movies and TV on their own Linux desktop, at a desk
with mouse and keyboard. The job is to find something to watch quickly and start
playing it, or pick up where they left off.

## Product Purpose

Patina is a personal desktop app for browsing and watching movies and TV. It
replaces the movie/TV part of the owner's doba web app with a faster native app.
Success means cached screens open instantly, playback starts in one or two clicks,
ads and popups don't escape the player, and the app stays light on memory and CPU.

## Positioning

A local-only, single-user viewer: TMDB metadata, a Rust core that caches
everything on disk, and a guarded player that blocks provider popups, redirects
and filter-listed ads. No accounts, sync or server.

## Operating Context

- Desktop window (default 1440×900, min 1024×640), and the owner's desktop
  uses text scaling (page CSS pixels are not window pixels).
- Mouse first, with full keyboard navigation (arrows, Enter, Esc, `/`).
- Playback happens in third-party embed providers inside a child webview, which
  Patina cannot style beyond its own top bar.

## Capabilities and Constraints

- Screens: Home, Movies, TV, Search, My List, Settings, onboarding, player.
- Details open as a modal over the page. The TV modal has seasons and episodes.
- Continue Watching (max 20), watchlist, auto next episode, hero trailer (muted
  YouTube), provider switcher, "Open in browser" fallback.
- Resource budget: browsing ≤ 250 MB total RSS, ~0% idle CPU, binary ≤ 15 MB.
  Motion uses transform/opacity only, with no heavy effects.
- Images come only from TMDB, served via `patina-img://` at fixed sizes.

## Brand Commitments

- Name: **Patina**. Personal use, no logo, palette or fonts committed yet.
- It should feel like Netflix / BingeBox (cinema-first, dark) without copying
  their look, names or assets.

## Evidence on Hand

- Real content is TMDB posters, backdrops, stills, titles and overviews at runtime.
  No testimonials, press or user counts exist, and none should be invented.

## Product Principles

1. Content leads: artwork is the interface, and the chrome stays quiet.
2. Never make the owner wait twice: anything seen once is instant after that.
3. One obvious next action: Play / Resume is always the strongest element.
4. Light by default: every effect has to justify its memory and CPU.
