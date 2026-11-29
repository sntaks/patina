# Patina

A desktop app for browsing movies and TV shows, keeping a watchlist and resuming what you were watching. Metadata comes from TMDB, so you need your own TMDB API read access token. Built for personal use.

Stack: Tauri 2, Rust, SvelteKit (Svelte 5, TypeScript), SQLite.

## Development

```sh
npm install
npm run tauri dev
```

Checks: `cargo test -p patina-core -p patina`, `cargo clippy -p patina-core -p patina --all-targets -- -D warnings`, `npm run check`.

### Linux dependencies

```sh
sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev build-essential curl wget file \
  gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav
```

## License

MIT
