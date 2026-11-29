<script lang="ts">
  import "../app.css";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { tokenStatus } from "$lib/api";
  import Nav from "$lib/components/Nav.svelte";
  import Toast from "$lib/components/Toast.svelte";
  import { toastError } from "$lib/stores/toast.svelte";

  let { children } = $props();

  const bare = $derived(page.url.pathname.startsWith("/onboarding") || page.url.pathname.startsWith("/watch"));

  $effect(() => {
    tokenStatus()
      .then((ok) => {
        if (!ok && !page.url.pathname.startsWith("/onboarding")) goto("/onboarding", { replaceState: true });
      })
      .catch(toastError);
  });
</script>

{#if !bare}
  <Nav />
{/if}
{@render children()}
<Toast />
