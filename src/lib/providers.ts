/** Display names, keyed like `PROVIDERS` in crates/patina-core/src/providers.rs (the two VidSrc entries are disambiguated here). */
export const PROVIDER_NAMES: Record<string, string> = {
  vidcore: "VidCore",
  vidrock: "VidRock",
  vixsrc: "VixSRC",
  vidfast: "VidFast",
  vidsrc_mov: "VidSrc.mov",
  vsembed: "VSEmbed",
  vidking: "VidKing",
};

/** Per docs/spike-results.md: ads only, or the domain doesn't resolve. */
const UNRELIABLE = new Set(["vidsrc_mov", "vsembed", "vidking"]);

export function providerLabel(key: string): string {
  const name = PROVIDER_NAMES[key] ?? key;
  return UNRELIABLE.has(key) ? `${name} (unreliable)` : name;
}
