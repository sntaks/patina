# Task 2 spike results: embed playback on WebKitGTK

Date: 2026-11-29. Linux (Ubuntu 26.04), WebKitGTK 2.52.6, Tauri 2.13, wry 0.58.
Each provider was loaded in a guarded child webview (`src-tauri/src/player.rs`)
with Movie 603 (The Matrix), and with TV 1399 S1E1 where it was tried. The
owner judged playback by eye; hosts, popups and messages come from the app log.

## Gate result: passed

At least one provider plays, so `PlayMode::Embedded` stays the default.
"Open in browser" remains a fallback action, not the primary Play action.

## Per provider (ordered as in `providers.rs`)

| Provider | Plays | Seek | Fullscreen | Hosts needed | Blocked | Progress events |
|---|---|---|---|---|---|---|
| vidcore | Yes | Works | Double-click and button; Esc exits | `vidcore.io` | ~27 popup attempts (`jp.hillscodger.qpon`) per session, neutralised | `PLAYER_EVENT` (`play`, `pause`, `timeupdate`), plus `MEDIA_DATA` |
| vidrock | Yes | Works | Button only (double-click does nothing); Esc exits | `vidrock.net` | popups `rq.voileexcels.cfd`, `www.opera.com`; trackers `t.dtscout.com`, `tags.crwdcntrl.net` | Ad messages only (`itIsMessageForCreative`) |
| vixsrc | Yes | **Seeking forward goes black** (no blocked load logged, so it looks like a WebKitGTK/GStreamer and stream incompatibility) | Double-click and button; Esc exits | `vixsrc.to` | none | `PLAYER_EVENT` (`play`, `pause`, `timeupdate`) |
| vidfast | Yes, after allowing its mirror | Not tested in depth | Not tested | `vidfast.pro`, `vidfast.vc` | none | None |
| vidsrc_mov | **No**: only a small ad shows | — | — | `vidsrc.mov`, `vidsrc.sh` | `stellarconductornexus.com`, `t.dtscout.com`, popup `interlinecustomroofingllc.com` | None |
| vsembed | No | — | — | `vsembed.ru` | `stellarconductornexus.com`, trackers | None |
| vidking | No: `www.vidking.net` did not resolve (DNS failure on the owner's network) | — | — | — | — | — |

### Update 2026-12-18

- vidsrc_mov and vsembed both load their player from `stellarconductornexus.com`. The guard now allows that host for these two providers only, and the player capability covers it.
- Evidence: an Android WebView probe on the owner's phone. With the host allowed, both played The Matrix with sound and seeking. vidsrc_mov showed closable in-page ads.
- Both stay marked unreliable in the UI, because the host may rotate.
- vidking was removed: `www.vidking.net` still fails DNS. Saved settings that list it are migrated on load.

## Progress message format (vidcore, vixsrc)

Both post the same shape to the top frame, so a single parser covers them:

```json
{"type":"PLAYER_EVENT","data":{"event":"timeupdate","currentTime":12,"duration":8175.7}}
```

`event` is one of `play`, `pause`, `timeupdate` (vixsrc also nests player state
under `data.data` on play/pause). There is no explicit `ended` event in the
samples. "Ended" means `currentTime >= duration - 1` on a `timeupdate`.

## Findings that changed the code

1. **Player sizing.** With desktop text scaling, the page's CSS pixel is not
   the window's logical pixel (the page reported 2021 px wide in a 1920 px
   window), so a player sized from `innerWidth/innerHeight` cut off the
   seek bar. Rust now sizes the player from the main webview's real size.
   The page only sends its top inset plus `innerWidth` for the ratio, and
   Rust re-fits on every window resize.
2. **Navigation guard.** Players navigate frames to `about:`, `data:` and
   `blob:` URLs. Blocking them made clicks and seeks go black. These are now
   allowed (`blob:` only when its origin is on the provider's allowlist).
   http(s) is still limited to the provider's hosts.
3. **Popup ads.** Denying `window.open` left click-swallowing overlays in
   place. The init script now replaces `window.open` in every frame with a
   stub that returns an inert fake window, so overlays think the popup
   opened. `on_new_window` still denies anything that gets through.
4. **Fullscreen and Esc.** Rust owns this logic. Frames report fullscreen
   changes and Esc. Esc while fullscreen exits fullscreen (in the window and
   in the page). Esc outside fullscreen closes the player. Closing the
   player always leaves fullscreen.
5. **Iframe fallback (`PlayerKind`) is not needed.** Every provider that
   plays works in the child webview, so v1 has no sandboxed-iframe path.

## Trailer check

A `youtube-nocookie.com` embed (`autoplay=1&mute=1`) in the main webview
autoplays muted on WebKitGTK. The hero trailer (Task 13) stays in scope.

Update (Task 15): this held only in dev (`http://localhost`). The release build
loads from `tauri://localhost`, which YouTube rejects with player Error 153, so the
trailer was dropped.

## Known issues

- vixsrc: seeking forward went black. Fixed in PR #18 (classic MSE instead of ManagedMediaSource).
- WebKit logs `Unable to open pipewire remote` at start. Audio still works.
- vidrock: double-click doesn't toggle fullscreen (provider behaviour).

## Budget (Task 15, release build, 2026-12-01)

Owner's machine: 6.7 GB RAM, with about 2 GB in swap during the runs. Memory is
`Pss + SwapPss` from `/proc/<pid>/smaps_rollup`, summed over `patina` and its WebKit
processes. PSS alone undercounted by up to 200 MB here because pages were swapped
out, so earlier PSS-only figures are not comparable.

| Metric | Target | Measured | |
|---|---|---|---|
| Release binary | ≤ 15 MB | 12.6 MB (`opt-level = "s"`) | ✅ |
| `.deb` | ≤ 15 MB | 5.5 MiB | ✅ |
| AppImage | not budgeted | 86.8 MiB (bundles WebKitGTK) | n/a |
| RAM browsing, X11 (cold launch, Home rails scrolled, Movies, TV, one modal) | ≤ 400 MB | 356–361 MB | ✅ |
| RAM idle on Home, X11 | ≤ 400 MB | 275 MB | ✅ |
| RAM idle on Home, Wayland | ≤ 400 MB | 314–316 MB | ✅ |
| RAM browsing, Wayland (one manual run by the owner, same route) | ≤ 400 MB | 323 MB | ✅ |
| RAM during playback (vidcore), X11 | not budgeted | 349 MB | n/a |
| RAM 30 s after leaving the player, X11 | within 30 MB of before playing (306 MB) | 295 MB | ✅ |
| CPU idle, window minimised (`pidstat 5 3`) | ~0% | patina 0.07%, WebKit 0.00% | ✅ |

The RAM target was 250 MB. The owner raised it to 400 MB after these measurements.

Levers applied: ad content filter (about 100 MB) loaded only while a player is open;
WebKit document-viewer cache model; no hero trailer.

Levers tried and rejected:
- `WEBKIT_DISABLE_COMPOSITING_MODE=1`: X11 browsing went up to 466 MB. Wayland idle 279 MB.
- `WEBKIT_DISABLE_DMABUF_RENDERER=1`: Wayland idle 277 MB (−40 MB), at a likely cost
  to video smoothness. Not adopted.

Wayland costs more than X11: Mesa/LLVM (about 23 MB of `libLLVM` mapped) is loaded in
both the UI and web processes, plus GL buffers.

Driving the app with xdotool through XWayland only works while Patina is the top
window. When a native Wayland window covers it, clicks go to that window (the pointer
reports the root window). That made hero Play look broken in earlier runs. With Patina
on top, hero Play and Continue Watching resume both open the player.

## Android release build (2026-12-18)

Signed release APK, arm64 only, on a Galaxy A55 (Android 17, WebView 159):

| Measure | Value |
|---|---|
| APK size | 13.0 MB (the debug APK is about 230 MB with line tables, 460 MB with full debug info) |
| App PSS after browsing, player closed | about 175 MB (`dumpsys meminfo`) |
| Network ad blocker build on first player open | 0.23 s (2.6 s in a debug build) |

There's no Android memory budget yet. A sensible ceiling, given the desktop budget of
400 MB and that Android draws in one process, would be 300 MB while playing; that still
needs a measurement taken during playback.

Providers on Android, guarded and ad-blocked: vidcore, vidrock, vidfast, vidsrc_mov and
vsembed play with no ads; popups are denied. vixsrc was failing everywhere that day,
including its own test player.
