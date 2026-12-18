<script lang="ts">
  import type { Card as CardData } from "$lib/api";
  import { gridNav } from "$lib/focus";
  import Card from "./Card.svelte";

  let { cards = [], loading = false }: { cards?: CardData[]; loading?: boolean } = $props();
</script>

{#if loading}
  <div class="grid" aria-hidden="true">
    {#each { length: 18 } as _, i (i)}<div class="skel"></div>{/each}
  </div>
{:else}
  <div class="grid" use:gridNav>
    {#each cards as card (card.media + card.id)}<Card card={{ ...card, rank: null }} />{/each}
  </div>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: var(--s6) var(--s3);
    padding: 0 var(--gutter) 96px;
    --card-w: 100%;
  }
  .skel {
    aspect-ratio: 2 / 3;
    border-radius: var(--r-md);
    background: var(--surface);
    animation: pulse 1.4s ease-in-out infinite alternate;
  }
  @keyframes pulse {
    to {
      opacity: 0.55;
    }
  }
  @media (max-width: 599px) {
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
      gap: var(--s4) var(--s2);
    }
  }
</style>
