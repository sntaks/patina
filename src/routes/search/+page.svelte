<script lang="ts">
  import { page } from "$app/state";
  import { search, type Card } from "$lib/api";
  import PosterGrid from "$lib/components/PosterGrid.svelte";
  import { toastError } from "$lib/stores/toast.svelte";

  const q = $derived((page.url.searchParams.get("q") ?? "").trim());

  let results = $state<Card[] | null>(null);
  let run = 0;

  $effect(() => {
    const query = q;
    const mine = ++run;
    results = null;
    if (!query) return;
    search(query)
      .then((r) => mine === run && (results = r))
      .catch((e) => {
        if (mine !== run) return;
        results = [];
        toastError(e);
      });
    return () => {
      run++;
    };
  });
</script>

<main>
  {#if !q}
    <p class="note">Search movies and TV by title.</p>
  {:else}
    <h1 class="title">Results for {q}</h1>
    {#if results === null}
      <PosterGrid loading />
    {:else if results.length === 0}
      <p class="note">Nothing found for "{q}".</p>
    {:else}
      <PosterGrid cards={results} />
    {/if}
  {/if}
</main>

<style>
  main {
    padding-top: calc(var(--nav-h) + var(--s6));
  }
  h1 {
    padding: 0 var(--gutter) var(--s5);
    font-size: var(--fs-xl);
    overflow-wrap: anywhere;
  }
  .note {
    margin: 0;
    padding: var(--s5) var(--gutter);
    color: var(--muted);
  }
</style>
