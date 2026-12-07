# Patina

A desktop app for browsing movies and TV shows, keeping a watchlist and resuming what you were watching. Metadata comes from TMDB, so you need your own TMDB API read access token. Built for personal use.

Stack: Tauri 2, Rust, SvelteKit (Svelte 5, TypeScript), SQLite.

![Patina home screen: featured title hero above the numbered Trending Movies Today rail](docs/screenshot.jpg)

## Download

Installers are on the [Releases](https://github.com/sntaks/patina/releases) page:

- **Windows:** `Patina_<version>_x64-setup.exe` or `.msi`. The installers are not code-signed, so SmartScreen shows "Windows protected your PC": choose *More info → Run anyway*.
- **Linux:** `.deb` (Debian/Ubuntu), `.rpm` (Fedora/openSUSE) or `.AppImage` (any distro: `chmod +x` and run).

## Development

```sh
npm install
npm run tauri dev
```

Checks: `cargo test -p patina-core -p patina`, `cargo clippy -p patina-core -p patina --all-targets -- -D warnings`, `npm run check`.

### Linux dependencies

```sh
sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libdbus-1-dev build-essential curl wget file \
  gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav
```

## Releasing

1. Bump the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json` (they must match), then run `cargo check` and `npm install` so `Cargo.lock` and `package-lock.json` follow.
2. Commit, then tag and push: `git tag v0.2.0 && git push origin v0.2.0`.
3. The `Release` workflow builds Windows and Linux and publishes the GitHub release once both builds pass. A version mismatch with the tag fails the run before anything builds.

## License

MIT
