<script lang="ts">
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import Icon from "./Icon.svelte";

  const links = [
    { href: "/", label: "Home" },
    { href: "/movies", label: "Movies" },
    { href: "/tv", label: "TV" },
    { href: "/list", label: "My List" },
  ];

  let solid = $state(false);
  let searching = $state(false);
  let query = $state("");
  let input = $state<HTMLInputElement>();
  let timer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    const onScroll = () => (solid = window.scrollY > 40);
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  });

  $effect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      const typing =
        t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement || !!t?.isContentEditable;
      if (e.key === "/" && !typing && !e.defaultPrevented && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        openSearch();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  $effect(() => {
    if ((page.url.pathname as string) === "/search") {
      searching = true;
      const q = page.url.searchParams.get("q") ?? "";
      // Never overwrite what the user is typing; only sync when the box isn't focused.
      if (document.activeElement !== input && q !== query.trim()) query = q;
    }
  });

  function openSearch() {
    searching = true;
    queueMicrotask(() => input?.focus());
  }

  function onInput() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const q = query.trim();
      goto(q ? `/search?q=${encodeURIComponent(q)}` : "/", { replaceState: (page.url.pathname as string) === "/search", keepFocus: true });
    }, 250);
  }

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      query = "";
      searching = false;
      input?.blur();
      if ((page.url.pathname as string) === "/search") goto("/");
    }
  }

  const active = (href: string) => (href === "/" ? page.url.pathname === "/" : page.url.pathname.startsWith(href));
</script>

<nav class="nav" class:solid aria-label="Main">
  <a class="brand" href="/" aria-label="Patina home">PATINA</a>
  <div class="links">
    {#each links as l (l.href)}
      <a href={l.href} class:on={active(l.href)} aria-current={active(l.href) ? "page" : undefined}>{l.label}</a>
    {/each}
  </div>
  <div class="tools">
    <div class="search" class:open={searching}>
      <button class="icon-btn" aria-label="Search (/)" aria-expanded={searching} onclick={openSearch}><Icon name="search" /></button>
      <input
        bind:this={input}
        bind:value={query}
        oninput={onInput}
        onkeydown={onSearchKey}
        onblur={() => !query && (searching = false)}
        type="search"
        placeholder="Titles, people, genres"
        aria-label="Search titles"
        tabindex={searching ? 0 : -1}
      />
    </div>
    <a class="icon-btn" href="/settings" aria-label="Settings" class:on={active("/settings")}><Icon name="gear" /></a>
  </div>
</nav>

<style>
  .nav {
    position: fixed;
    inset: 0 0 auto;
    z-index: 40;
    height: var(--nav-h);
    display: flex;
    align-items: center;
    gap: var(--s6);
    padding: 0 var(--gutter);
    background: linear-gradient(180deg, rgba(0, 0, 0, 0.6), transparent);
  }
  .nav::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: -1;
    background: rgba(9, 28, 24, 0.95);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
    opacity: 0;
    transition: opacity var(--t-med) var(--ease);
  }
  .nav.solid::before {
    opacity: 1;
  }
  .brand {
    font-weight: 900;
    font-variation-settings: "wdth" var(--title-wdth);
    letter-spacing: 0.14em;
    font-size: 20px;
    color: var(--accent-hi);
  }
  .links {
    display: flex;
    gap: var(--s1);
  }
  .links a {
    padding: 7px 12px;
    border-radius: var(--r-pill);
    color: var(--muted);
    font-weight: 500;
    transition: color var(--t-fast) var(--ease);
  }
  .links a:hover {
    color: var(--text);
  }
  .links a.on {
    background: var(--accent-wash);
    color: var(--accent-hi);
    font-weight: 650;
  }
  .tools {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: var(--s1);
  }
  .search {
    display: flex;
    align-items: center;
    border-radius: var(--r-pill);
    border: 1px solid transparent;
    transition:
      background-color var(--t-med) var(--ease),
      border-color var(--t-med) var(--ease);
  }
  .search input {
    width: 0;
    padding: 0;
    border: 0;
    background: none;
    outline: none;
    opacity: 0;
    transition:
      width var(--t-slow) var(--ease),
      opacity var(--t-fast) var(--ease);
  }
  .search.open {
    background: var(--scrim);
    border-color: var(--line);
  }
  .search:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .search.open input {
    width: 240px;
    padding-right: var(--s3);
    opacity: 1;
  }
  .search input::placeholder {
    color: var(--faint);
  }
  .search input::-webkit-search-cancel-button {
    display: none;
  }
  .tools a.on {
    color: var(--accent-hi);
  }
</style>
