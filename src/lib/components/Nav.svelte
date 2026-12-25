<script lang="ts">
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import Icon from "./Icon.svelte";

  const links = [
    { href: "/", label: "Home", icon: "home" },
    { href: "/movies", label: "Movies", icon: "film" },
    { href: "/tv", label: "TV", icon: "tv" },
    { href: "/list", label: "My List", icon: "bookmark" },
  ] as const;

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

  // Pages with the tab bar pad their end so it never covers content (app.css).
  $effect(() => {
    document.body.classList.add("has-tabs");
    return () => document.body.classList.remove("has-tabs");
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

<nav class="nav" class:solid class:searching aria-label="Main">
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

<!-- Phones only: the same four sections, within thumb reach. -->
<nav class="tabs" aria-label="Sections">
  {#each links as l (l.href)}
    <a href={l.href} class:on={active(l.href)} aria-current={active(l.href) ? "page" : undefined}>
      <span class="tab-icon"><Icon name={l.icon} /></span>
      <span>{l.label}</span>
    </a>
  {/each}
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
    padding: var(--safe-top) var(--gutter) 0;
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

  .tabs {
    display: none;
  }

  @media (pointer: coarse) {
    .links a {
      padding: 11px 16px;
    }
  }

  @media (max-width: 599px) {
    .nav {
      gap: var(--s3);
    }
    .links {
      display: none;
    }
    .brand {
      font-size: 18px;
    }
    /* An open search takes the whole bar. */
    .nav.searching .brand {
      display: none;
    }
    .nav.searching .tools,
    .search.open {
      flex: 1;
    }
    .search.open input {
      width: 100%;
    }

    .tabs {
      position: fixed;
      inset: auto 0 0;
      z-index: 40;
      height: var(--tabs-h);
      padding: 0 var(--s2) var(--safe-bottom);
      display: grid;
      grid-template-columns: repeat(4, 1fr);
      background: #091c18;
      border-top: 1px solid var(--line);
      box-shadow: 0 -6px 18px rgba(0, 0, 0, 0.35);
    }
    .tabs a {
      display: grid;
      place-content: center;
      justify-items: center;
      gap: 2px;
      color: var(--muted);
      font-size: var(--fs-xs);
      font-weight: 550;
      -webkit-tap-highlight-color: transparent;
    }
    .tab-icon {
      display: grid;
      place-items: center;
      width: 52px;
      height: 30px;
      border-radius: var(--r-pill);
      transition: background-color var(--t-fast) var(--ease);
    }
    .tab-icon :global(svg) {
      width: 22px;
      height: 22px;
    }
    .tabs a.on {
      color: var(--accent-hi);
      font-weight: 650;
    }
    .tabs a.on .tab-icon {
      background: var(--accent-wash);
    }
  }
</style>
