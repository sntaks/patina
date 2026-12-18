/** "2h 16m", "52m", "2h". */
export function formatRuntime(minutes: number): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return `${m}m`;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

const releaseFmt = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });

/** "12 Mar 2026", "Coming 4 Jun 2027" for a future date, else the year alone. */
export function formatRelease(c: { release_date?: string | null; year: number | null }, now = new Date()): string | null {
  if (c.release_date) {
    const d = new Date(`${c.release_date}T00:00:00Z`);
    if (!Number.isNaN(d.getTime())) {
      const s = releaseFmt.format(d);
      return d > now ? `Coming ${s}` : s;
    }
  }
  return c.year ? String(c.year) : null;
}

/** "512 KB", "123.4 MB", "1.2 GB". */
export function formatBytes(bytes: number): string {
  const units = ["B", "KB", "MB", "GB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return i === 0 ? `${v} B` : `${v.toFixed(1)} ${units[i]}`;
}
