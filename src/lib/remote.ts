// D-pad navigation for TV remotes. Arrow keys the rails don't already handle move focus to
// the nearest focusable element in that direction. Only on devices with no pointer (TVs), so
// desktop keyboard behaviour is unchanged.

type Dir = "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight";
const DIRS: readonly string[] = ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"];
const FOCUSABLE = "a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea, [tabindex]";

export const REMOTE_QUERY = "(pointer: none)";
/** Set on <html> while a remote is the only input; the CSS keys its TV rules off it. */
export const REMOTE_ATTR = "data-remote";

/** Index of the rect nearest to `from` in direction `dir`, favouring ones in line with it; -1 if none lies that way. */
export function pickNext(from: DOMRect, rects: DOMRect[], dir: Dir): number {
  const fx = from.left + from.width / 2;
  const fy = from.top + from.height / 2;
  let best = -1;
  let bestScore = Infinity;
  rects.forEach((r, i) => {
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    const vertical = dir === "ArrowUp" || dir === "ArrowDown";
    // Ahead: past the current element's edge in that direction, not merely off-centre.
    const ahead =
      dir === "ArrowDown" ? r.top >= from.bottom - 2 :
      dir === "ArrowUp" ? r.bottom <= from.top + 2 :
      dir === "ArrowRight" ? r.left >= from.right - 2 :
      r.right <= from.left + 2;
    if (!ahead) return;
    const along = vertical ? Math.abs(cy - fy) : Math.abs(cx - fx);
    const across = vertical ? Math.abs(cx - fx) : Math.abs(cy - fy);
    const score = along + across * 2;
    if (score < bestScore) {
      bestScore = score;
      best = i;
    }
  });
  return best;
}

function candidates(scope: ParentNode, current: Element | null): HTMLElement[] {
  return [...scope.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => {
    if (el === current || el.closest("[inert]")) return false;
    // Roving-focus rails park their other cards at tabindex -1; those are still places to go.
    if (el.getAttribute("tabindex") === "-1" && !el.matches("[data-nav]")) return false;
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return false;
    // checkVisibility also sees faded-out ancestors (the hero's hidden slides); older TV WebViews lack it.
    if (typeof el.checkVisibility === "function") return el.checkVisibility({ opacityProperty: true, visibilityProperty: true });
    const s = getComputedStyle(el);
    return s.visibility !== "hidden" && s.opacity !== "0";
  });
}

function focusEl(el: HTMLElement) {
  el.focus({ preventScroll: true });
  el.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
}

/** Starts remote navigation; returns the cleanup. */
export function startRemoteNav(): () => void {
  const root = document.documentElement;
  const remote = matchMedia(REMOTE_QUERY);
  const sync = () => root.toggleAttribute(REMOTE_ATTR, remote.matches);
  sync();
  remote.addEventListener("change", sync);
  const onKey = (e: KeyboardEvent) => {
    if (!root.hasAttribute(REMOTE_ATTR) || e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || !DIRS.includes(e.key)) return;
    const dir = e.key as Dir;
    const active = document.activeElement as HTMLElement | null;
    // Left/Right move the caret inside text fields.
    if (active?.matches("input, textarea") && (dir === "ArrowLeft" || dir === "ArrowRight")) return;
    const scope: ParentNode = document.querySelector("dialog[open]") ?? document;
    const list = candidates(scope, active);
    if (!active || active === document.body || !(scope as Node).contains(active)) {
      const first = list.find((el) => el.matches("[data-hero-play]")) ?? list[0];
      if (first) {
        e.preventDefault();
        focusEl(first);
      }
      return;
    }
    const i = pickNext(active.getBoundingClientRect(), list.map((el) => el.getBoundingClientRect()), dir);
    if (i < 0) return;
    e.preventDefault();
    focusEl(list[i]);
  };
  window.addEventListener("keydown", onKey);
  return () => {
    window.removeEventListener("keydown", onKey);
    remote.removeEventListener("change", sync);
  };
}
