// Roving-focus keyboard navigation for rails (Left/Right/Home/End, Up/Down between rails) and poster grids.
// A "cell" is a direct child of the row that contains a `[data-nav]` primary button; other children (skeletons) are ignored.
import type { Action } from "svelte/action";

const PRIMARY = "[data-nav]";
const ROW = "[data-rail-row]";

/** Index of the target whose centre x is closest to `x`; -1 when there are no targets. */
export function nearestIndex(targets: { x: number }[], x: number): number {
  let best = -1;
  let bestDist = Infinity;
  for (let i = 0; i < targets.length; i++) {
    const d = Math.abs(targets[i].x - x);
    if (d < bestDist) {
      best = i;
      bestDist = d;
    }
  }
  return best;
}

function primaries(row: Element): HTMLElement[] {
  return [...row.children]
    .map((c) => c.querySelector<HTMLElement>(PRIMARY))
    .filter((el): el is HTMLElement => el !== null);
}

const cellOf = (row: Element, node: EventTarget | null) => [...row.children].find((c) => c.contains(node as Node));

const centreX = (el: HTMLElement) => {
  const r = el.getBoundingClientRect();
  return r.left + r.width / 2;
};

function reducedMotion() {
  return matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function go(el: HTMLElement) {
  el.focus({ preventScroll: true });
  el.scrollIntoView({
    block: "nearest",
    inline: "nearest",
    behavior: reducedMotion() ? "auto" : "smooth",
  });
}

function ignored(e: KeyboardEvent) {
  const t = e.target as HTMLElement;
  return (
    e.defaultPrevented ||
    e.altKey ||
    e.ctrlKey ||
    e.metaKey ||
    e.shiftKey ||
    t.closest("input, select, textarea, dialog[open]") !== null
  );
}

/**
 * Roving tabindex: only the active cell's primary button is a tab stop, and only the active cell's other
 * buttons (panel actions) stay tabbable, so Tab goes card -> its actions -> out of the row.
 */
function rove(row: HTMLElement) {
  let active: Element | undefined;

  function apply() {
    const cells = [...row.children].filter((c) => c.querySelector(PRIMARY));
    if (!active || !cells.includes(active)) active = cells[0];
    for (const c of cells) {
      const on = c === active;
      for (const b of c.querySelectorAll<HTMLElement>("button")) {
        b.tabIndex = on ? 0 : -1;
      }
    }
  }

  const onFocusIn = (e: FocusEvent) => {
    const cell = cellOf(row, e.target);
    if (cell && cell !== active && cell.querySelector(PRIMARY)) {
      active = cell;
      apply();
    }
  };

  apply();
  const mo = new MutationObserver(apply);
  mo.observe(row, { childList: true });
  row.addEventListener("focusin", onFocusIn);
  return () => {
    mo.disconnect();
    row.removeEventListener("focusin", onFocusIn);
  };
}

/** Left/Right/Home/End within one rail. Up/Down are handled by `railsGroup`. */
export const railNav: Action<HTMLElement> = (row) => {
  row.setAttribute("data-rail-row", "");
  const stop = rove(row);

  function onKey(e: KeyboardEvent) {
    if (ignored(e)) return;
    const items = primaries(row);
    const cell = cellOf(row, e.target);
    const cur = items.findIndex((el) => cell?.contains(el));
    if (cur < 0) return;
    let next = cur;
    if (e.key === "ArrowRight") next = Math.min(cur + 1, items.length - 1);
    else if (e.key === "ArrowLeft") next = Math.max(cur - 1, 0);
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = items.length - 1;
    else return;
    e.preventDefault();
    go(items[next]);
  }

  row.addEventListener("keydown", onKey);
  return {
    destroy() {
      row.removeEventListener("keydown", onKey);
      stop();
    },
  };
};

/** Focus the first card of the first rail (used by the hero's Down key). */
export function focusFirstRail(): boolean {
  for (const row of document.querySelectorAll(ROW)) {
    const first = primaries(row)[0];
    if (first) {
      go(first);
      return true;
    }
  }
  return false;
}

/** Up/Down between the rails inside the container; Up from the first rail goes to the hero Play button. */
export const railsGroup: Action<HTMLElement> = (box) => {
  function onKey(e: KeyboardEvent) {
    if ((e.key !== "ArrowUp" && e.key !== "ArrowDown") || ignored(e)) return;
    const row = (e.target as HTMLElement).closest<HTMLElement>(ROW);
    if (!row || !box.contains(row)) return;
    const rows = [...box.querySelectorAll<HTMLElement>(ROW)].filter((r) => primaries(r).length > 0);
    const at = rows.indexOf(row);
    const cell = cellOf(row, e.target);
    const col = primaries(row).findIndex((el) => cell?.contains(el));
    if (at < 0 || col < 0) return;

    if (e.key === "ArrowUp" && at === 0) {
      const play = [...document.querySelectorAll<HTMLElement>("[data-hero-play]")].find((b) => !b.closest("[inert]"));
      if (!play) return;
      e.preventDefault();
      go(play);
      return;
    }
    e.preventDefault();
    const target = rows[at + (e.key === "ArrowDown" ? 1 : -1)];
    if (!target) return;
    const items = primaries(target);
    const rects = items.map((el) => el.getBoundingClientRect());
    // Rails skipped by content-visibility report empty boxes: keep the column instead.
    const measured = rects.some((r) => r.width > 0);
    const x = centreX(primaries(row)[col]);
    const i = measured ? nearestIndex(rects.map((r) => ({ x: r.left + r.width / 2 })), x) : Math.min(col, items.length - 1);
    go(items[i]);
  }

  box.addEventListener("keydown", onKey);
  return { destroy: () => box.removeEventListener("keydown", onKey) };
};

/** Arrow keys over a wrapping grid, with the same roving tabindex. */
export const gridNav: Action<HTMLElement> = (grid) => {
  const stop = rove(grid);

  function onKey(e: KeyboardEvent) {
    if (ignored(e)) return;
    const items = primaries(grid);
    const cell = cellOf(grid, e.target);
    const cur = items.findIndex((el) => cell?.contains(el));
    if (cur < 0) return;
    let next = cur;
    if (e.key === "ArrowRight") next = Math.min(cur + 1, items.length - 1);
    else if (e.key === "ArrowLeft") next = Math.max(cur - 1, 0);
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = items.length - 1;
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const down = e.key === "ArrowDown";
      const rects = items.map((el) => el.getBoundingClientRect());
      const top = rects[cur].top;
      const beyond = rects.map((r, i) => ({ r, i })).filter(({ r }) => (down ? r.top > top + 1 : r.top < top - 1));
      if (beyond.length === 0) return;
      const rowTop = down ? Math.min(...beyond.map(({ r }) => r.top)) : Math.max(...beyond.map(({ r }) => r.top));
      const line = beyond.filter(({ r }) => Math.abs(r.top - rowTop) <= 1);
      const x = rects[cur].left + rects[cur].width / 2;
      next = line[nearestIndex(line.map(({ r }) => ({ x: r.left + r.width / 2 })), x)].i;
    } else return;
    e.preventDefault();
    go(items[next]);
  }

  grid.addEventListener("keydown", onKey);
  return {
    destroy() {
      grid.removeEventListener("keydown", onKey);
      stop();
    },
  };
};
