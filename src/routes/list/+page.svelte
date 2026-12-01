<script lang="ts">
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { watchlistList, type Card } from "$lib/api";
  import PosterGrid from "$lib/components/PosterGrid.svelte";
  import { toastError } from "$lib/stores/toast.svelte";

  let items = $state<Card[] | null>(null);
  let run = 0;

  function load() {
    const mine = ++run;
    watchlistList()
      .then((r) => mine === run && (items = r))
      .catch((e) => {
        if (mine !== run) return;
        items ??= [];
        toastError(e);
      });
  }

  // Initial load, and again when the details modal closes (items may have been removed there).
  let hadTitle: boolean | undefined;
  $effect(() => {
    const hasTitle = page.url.searchParams.has("title");
    if (hadTitle === undefined || (hadTitle && !hasTitle)) load();
    hadTitle = hasTitle;
  });

  onMount(() => {
    const onVisible = () => document.visibilityState === "visible" && load();
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      run++;
      document.removeEventListener("visibilitychange", onVisible);
    };
  });
</script>

<main>
  <h1 class="title">My List</h1>
  {#if items === null}
    <PosterGrid loading />
  {:else if items.length === 0}
    <p class="note">Titles you add with + My List show up here.</p>
    <p class="note back"><a class="link" href="/">Back to Home</a></p>
  {:else}
    <PosterGrid cards={items} />
  {/if}
</main>

<style>
  main {
    padding-top: calc(var(--nav-h) + var(--s6));
  }
  h1 {
    padding: 0 var(--gutter) var(--s5);
    font-size: var(--fs-xl);
  }
  .note {
    margin: 0;
    padding: 0 var(--gutter);
    color: var(--muted);
  }
  .back {
    padding-top: var(--s3);
  }
  .link {
    color: var(--accent-hi);
    text-decoration: underline;
  }
</style>
