import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type MediaKind = "movie" | "tv";
export type Page = "home" | "movies" | "tv";
export type PlayMode = "embedded" | "external";
export type ImageSize = "w300" | "w342" | "w500" | "w780" | "w1280";

export type RailKey =
  | { kind: "continue_watching" }
  | { kind: "trending_day"; args: MediaKind }
  | { kind: "trending_week"; args: MediaKind }
  | { kind: "popular"; args: MediaKind }
  | { kind: "top_rated"; args: MediaKind }
  | { kind: "now_playing" }
  | { kind: "on_the_air" }
  | { kind: "genre"; args: [MediaKind, number] }
  | { kind: "recommendations"; args: [MediaKind, number] };

export interface PlayRequest {
  media: MediaKind;
  tmdb_id: number;
  imdb_id: string | null;
  season: number | null;
  episode: number | null;
  provider: string | null;
}

export interface Card {
  id: number;
  media: MediaKind;
  title: string;
  year: number | null;
  /** YYYY-MM-DD release (movie) or first-air (TV) date; null in old My List rows. */
  release_date: string | null;
  poster: string | null;
  backdrop: string | null;
  rating: number;
  genre_ids: number[];
  rank: number | null;
}

export interface HeroItem {
  card: Card;
  overview: string;
  genres: string[];
  logo: string | null;
}

export interface Rail {
  key: RailKey;
  title: string;
  items: Card[];
}

export interface RailPage {
  items: Card[];
  page: number;
  total_pages: number;
}

export interface SeasonSummary {
  number: number;
  episode_count: number;
}

export interface CastMember {
  name: string;
  character: string;
  profile: string | null;
}

export interface Details {
  card: Card;
  overview: string;
  runtime: number | null;
  seasons: SeasonSummary[];
  genres: string[];
  cast: CastMember[];
  trailer_key: string | null;
  imdb_id: string | null;
  recommendations: Card[];
}

export interface Episode {
  number: number;
  name: string;
  overview: string;
  still: string | null;
  runtime: number | null;
  air_date: string | null;
}

export interface Season {
  number: number;
  episodes: Episode[];
}

export interface ContinueEntry {
  tmdb_id: number;
  media: MediaKind;
  title: string;
  backdrop: string | null;
  season: number | null;
  episode: number | null;
  provider: string | null;
  /** Percent watched, 0 to 100. */
  progress: number | null;
  started_at: number;
  updated_at: number;
}

export interface Settings {
  default_provider: string;
  provider_order: string[];
  auto_next_secs: number;
  play_mode: PlayMode;
}

/** CSS-pixel insets of the player area (top bar, bottom strip, right panel) and the page's CSS width. */
export interface Inset {
  top: number;
  css_width: number;
  bottom?: number;
  right?: number;
}

export type AppErrorKind =
  "network" | "tmdb" | "no_token" | "invalid_request" | "upstream" | "storage" | "keyring_locked" | "player";

export interface AppError {
  kind: AppErrorKind;
  message: string;
}

export function isAppError(e: unknown): e is AppError {
  return (
    typeof e === "object" &&
    e !== null &&
    typeof (e as AppError).kind === "string" &&
    typeof (e as AppError).message === "string"
  );
}

/** A player control relayed by Rust: `esc` (leave the player) or `active` (pointer activity). */
export interface PlayerEvent {
  patina: string;
}

export interface PlayerProgress {
  pct: number;
  current: number;
  duration: number;
  event: "play" | "pause" | "timeupdate" | "other";
}

export const getLayout = (page: Page) =>
  invoke<RailKey[]>("get_layout", { page });
export const getRail = (key: RailKey) => invoke<Rail>("get_rail", { key });
export const getRailPage = (key: RailKey, page: number) =>
  invoke<RailPage>("get_rail_page", { key, page });
export const getHero = (media: MediaKind) =>
  invoke<HeroItem[]>("get_hero", { media });
export const getDetails = (media: MediaKind, id: number) =>
  invoke<Details>("get_details", { media, id });
export const getSeason = (id: number, season: number) =>
  invoke<Season>("get_season", { id, season });
export const getGenres = (media: MediaKind) =>
  invoke<[number, string][]>("get_genres", { media });
export const search = (query: string) => invoke<Card[]>("search", { query });

export const watchlistAdd = (card: Card) =>
  invoke<void>("watchlist_add", { card });
export const watchlistRemove = (media: MediaKind, id: number) =>
  invoke<void>("watchlist_remove", { media, id });
export const watchlistList = () => invoke<Card[]>("watchlist_list");
export const watchlistContains = (media: MediaKind, id: number) =>
  invoke<boolean>("watchlist_contains", { media, id });

export const continueUpsert = (entry: ContinueEntry) =>
  invoke<void>("continue_upsert", { entry });
export const continueProgress = (media: MediaKind, id: number, pct: number) =>
  invoke<void>("continue_progress", { media, id, pct });
export const continueRemove = (media: MediaKind, id: number) =>
  invoke<void>("continue_remove", { media, id });
export const continueList = () => invoke<ContinueEntry[]>("continue_list");

export const nextEpisode = (id: number, season: number, episode: number) =>
  invoke<[number, number] | null>("next_episode", { id, season, episode });

export type PlatformInfo = { embedded_playback: boolean };
let platformInfoOnce: Promise<PlatformInfo> | null = null;
/** Fixed for the app's lifetime, so it's fetched once. */
export const platformInfo = () => (platformInfoOnce ??= invoke<PlatformInfo>("platform_info"));

export const settingsGet = () => invoke<Settings>("settings_get");
export const settingsSet = (settings: Settings) =>
  invoke<void>("settings_set", { settings });

export const tokenSet = (token: string) => invoke<void>("token_set", { token });
export type TokenStatus = "connected" | "missing" | "locked";
export const tokenStatus = () => invoke<TokenStatus>("token_status");
export const tokenClear = () => invoke<void>("token_clear");

/** Bytes freed across cached responses and images. */
export const cacheClear = () => invoke<number>("cache_clear");

export const openExternal = (req: PlayRequest) =>
  invoke<void>("open_external", { req });

/** Resolves to the embed URL being played. */
export const playerOpen = (req: PlayRequest, inset: Inset) =>
  invoke<string>("player_open", { req, inset });
export const playerBounds = (inset: Inset) =>
  invoke<void>("player_bounds", { inset });
export const playerClose = () => invoke<void>("player_close");

export const onCacheUpdated = (
  cb: (key: string) => void,
): Promise<UnlistenFn> =>
  listen<{ key: string }>("cache:updated", (e) => cb(e.payload.key));

export const onPlayerEvent = (
  cb: (payload: PlayerEvent) => void,
): Promise<UnlistenFn> =>
  listen<PlayerEvent>("player:event", (e) => cb(e.payload));

export const onPlayerProgress = (
  cb: (p: PlayerProgress) => void,
): Promise<UnlistenFn> =>
  listen<PlayerProgress>("player:progress", (e) => cb(e.payload));

/** Fires once per opened player, when Rust reveals it after the provider page has loaded. */
export const onPlayerReady = (cb: () => void): Promise<UnlistenFn> =>
  listen("player:ready", () => cb());

/** Fires once per player session, when playback reaches the last second. */
export const onPlayerEnded = (cb: () => void): Promise<UnlistenFn> =>
  listen("player:ended", () => cb());

const IMAGE_SCHEME = "patina-img";

// Linux and macOS serve custom schemes as `scheme://localhost`; Windows and
// Android rewrite them to `http://scheme.localhost`.
function imageBase(): string {
  const httpStyle =
    typeof navigator !== "undefined" &&
    /Windows|Android/i.test(navigator.userAgent);
  return httpStyle
    ? `http://${IMAGE_SCHEME}.localhost`
    : `${IMAGE_SCHEME}://localhost`;
}

/** URL of a TMDB image served by the local cache. `path` starts with `/`, e.g. `/abc.jpg`. */
export function img(size: ImageSize, path: string): string {
  return `${imageBase()}/${size}${path}`;
}
