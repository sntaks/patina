import { isAppError } from "$lib/api";

export type ToastKind = "info" | "error";
export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
}

let nextId = 1;
export const toasts = $state<Toast[]>([]);

export function toast(message: string, kind: ToastKind = "info", ms = 4000) {
  const id = nextId++;
  toasts.push({ id, kind, message });
  setTimeout(() => dismiss(id), ms);
}

export function dismiss(id: number) {
  const i = toasts.findIndex((t) => t.id === id);
  if (i >= 0) toasts.splice(i, 1);
}

/** Human message for a command failure. */
export function errorMessage(e: unknown): string {
  if (!isAppError(e)) return "Something went wrong.";
  switch (e.kind) {
    case "network":
      return "You're offline or TMDB isn't reachable. Showing what's saved.";
    case "no_token":
      return "Add your TMDB token in Settings to load new titles.";
    case "tmdb":
      return "TMDB refused the request. Check your token in Settings.";
    case "upstream":
      return "TMDB sent something Patina didn't understand. Try again later.";
    case "storage":
      return "Patina couldn't read or write its local data.";
    case "keyring_locked":
      return "Your keyring is locked. Unlock it and try again.";
    default:
      return e.message;
  }
}

export function toastError(e: unknown) {
  toast(errorMessage(e), "error");
}
