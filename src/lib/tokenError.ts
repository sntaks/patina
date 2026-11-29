import { isAppError } from "$lib/api";

/** User-facing copy for a failed `tokenSet`. */
export function tokenErrorMessage(err: unknown): string {
  if (!isAppError(err)) return "Patina couldn't save the token. Try again.";
  switch (err.kind) {
    case "tmdb":
      return "TMDB didn't accept that token. Check you copied the whole thing.";
    case "network":
      return "Couldn't reach TMDB. Check your connection and try again.";
    case "invalid_request":
      return "Paste a token first.";
    default:
      return "Patina couldn't save the token. Try again.";
  }
}
