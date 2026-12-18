/** Display names, keyed like `PROVIDERS` in crates/patina-core/src/providers.rs (the two VidSrc entries are disambiguated here). */
export const PROVIDER_NAMES: Record<string, string> = {
  vidcore: "VidCore",
  vidrock: "VidRock",
  vixsrc: "VixSRC",
  vidfast: "VidFast",
  vidsrc_mov: "VidSrc.mov",
  vsembed: "VSEmbed",
};

/** Per docs/spike-results.md: their shared player host may rotate. */
const UNRELIABLE = new Set(["vidsrc_mov", "vsembed"]);

export function providerLabel(key: string): string {
  const name = PROVIDER_NAMES[key] ?? key;
  return UNRELIABLE.has(key) ? `${name} (unreliable)` : name;
}
