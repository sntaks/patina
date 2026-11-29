---
version: 1
slug: "src-routes-layout-svelte"
primary_target: "src/routes/+layout.svelte"
related_targets: []
---

## Scope
App shell for Patina (Operate mode): design tokens, layout, top nav, toast, onboarding. Later screens (Home, Movies, TV, Search, My List, Settings, details modal, player bar) inherit it.

## Direction contract
THESIS: A streaming app that belongs to the name. It's cast bronze aged to verdigris, so the shell is a cool green-black instead of the category's neutral black-and-red. It refuses the default arrangement of grey screen plus one red accent.
OWN-WORLD: Green-black ground (#0b100e) with a soft verdigris glow top-right. Raised surfaces are deep patina greens. Verdigris (#4cc3a5 / #7fe0c6) carries the Play actions, the selection, focus and progress. Brass (#e0b97f) and bronze (#c99357) carry row titles, ratings and rank outlines. Archivo variable is self-hosted: condensed (wdth 66, weight 860, uppercase) for titles, normal width for the UI.
STORY: The owner opens the app, sees what is trending and what they were watching, and plays within one or two clicks. Nothing waits twice.
FIRST VIEWPORT: Transparent nav over a full-bleed hero (about 80vh): title logo, meta, 3-line overview, verdigris Play and translucent More Info. The first row overlaps the hero bottom. The nav turns solid green-black after 40px of scroll, with a verdigris pill on the active link.
SIGNATURE: Watch progress shown as verdigris forming along the bottom edge of a card (mottled gradient). The same verdigris edge is the keyboard focus ring.
RISK: Verdigris over warm or red backdrops can read muddy, so hero scrims stay strong. Glow and gradients are kept cheap (static, no blur filters).
seed: none (pinned by the owner's choice among three mockups, design-mockups/b-bronze-verdigris-bold.html)
