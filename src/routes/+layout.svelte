<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { tokenStatus } from "$lib/api";
  import DetailsModal from "$lib/components/DetailsModal.svelte";
  import Nav from "$lib/components/Nav.svelte";
  import Toast from "$lib/components/Toast.svelte";
  import { toastError } from "$lib/stores/toast.svelte";

  let { children } = $props();

  const bare = $derived(page.url.pathname.startsWith("/onboarding") || page.url.pathname.startsWith("/watch"));

  // Hold the app until the token check resolves, so Home never flashes before onboarding.
  let ready = $state(false);

  onMount(() => {
    tokenStatus()
      .then(async (ok) => {
        if (!ok && !page.url.pathname.startsWith("/onboarding")) await goto("/onboarding", { replaceState: true });
      })
      .catch(toastError)
      .finally(() => (ready = true));
  });
</script>

{#if ready}
  {#if !bare}
    <Nav />
  {/if}
  {@render children()}
  {#if !bare}
    <DetailsModal />
  {/if}
{/if}
<Toast />
