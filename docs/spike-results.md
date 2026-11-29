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

## Known issues

- vixsrc: seeking forward goes black. It is ordered third for that reason.
- WebKit logs `Unable to open pipewire remote` at start. Audio still works.
- vidrock: double-click doesn't toggle fullscreen (provider behaviour).
- Resource budget numbers are measured in Task 15, not here.
