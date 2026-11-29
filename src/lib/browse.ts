import { goto } from "$app/navigation";
import { page } from "$app/state";
import type { MediaKind } from "$lib/api";

/** Task 10's details modal reads the `title` query param. Switching titles inside an open modal replaces the entry. */
export function openDetails(media: MediaKind, id: number): void {
  void goto(`${page.url.pathname}?title=${media}-${id}`, {
    noScroll: true,
    keepFocus: true,
    replaceState: page.url.searchParams.has("title"),
  });
}

export function play(media: MediaKind, id: number, season?: number | null, episode?: number | null): void {
  const path =
    media === "movie" ? `/watch/movie/${id}` : `/watch/tv/${id}/${season ?? 1}/${episode ?? 1}`;
  void goto(path);
}
