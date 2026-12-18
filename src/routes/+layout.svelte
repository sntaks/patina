<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { tokenStatus } from "$lib/api";
  import { startRemoteNav } from "$lib/remote";
  import DetailsModal from "$lib/components/DetailsModal.svelte";
  import Nav from "$lib/components/Nav.svelte";
  import Toast from "$lib/components/Toast.svelte";
  import { toastError } from "$lib/stores/toast.svelte";

  let { children } = $props();

  const watching = $derived(page.url.pathname.startsWith("/watch"));
  const bare = $derived(page.url.pathname.startsWith("/onboarding") || watching);

  // Hold the app until the token check resolves, so Home never flashes before onboarding. /watch has its own error path.
  let ready = $state(false);
  let locked = $state(false);
  let checking = $state(false);

  async function checkToken() {
    checking = true;
    try {
      const status = await tokenStatus();
      locked = status === "locked";
      if (status === "missing" && !page.url.pathname.startsWith("/onboarding")) {
        await goto("/onboarding", { replaceState: true });
      }
    } catch (e) {
      toastError(e);
    } finally {
      checking = false;
      ready = true;
    }
  }

  onMount(checkToken);
  onMount(startRemoteNav);

  // While anything scrolls, cards ignore the pointer, so posters sliding under a still
  // cursor don't scale, open their panel or start a dwell timer on every frame.
  onMount(() => {
    const root = document.documentElement;
    let idle: ReturnType<typeof setTimeout> | undefined;
    const onScroll = () => {
      if (!root.hasAttribute("data-scrolling")) root.setAttribute("data-scrolling", "");
      clearTimeout(idle);
      idle = setTimeout(() => root.removeAttribute("data-scrolling"), 150);
    };
    document.addEventListener("scroll", onScroll, { capture: true, passive: true });
    return () => {
      document.removeEventListener("scroll", onScroll, { capture: true });
      clearTimeout(idle);
      root.removeAttribute("data-scrolling");
    };
  });
</script>

{#if ready && locked && !watching}
  <main class="locked">
    <p>Your keyring is locked. Unlock it to use your saved TMDB token.</p>
    <button class="btn btn-play" onclick={checkToken} disabled={checking}>Try again</button>
  </main>
{:else if ready || watching}
  {#if !bare}
    <Nav />
  {/if}
  {@render children()}
  {#if !bare}
    <DetailsModal />
  {/if}
{/if}
<Toast />

<style>
  .locked {
    min-height: 100vh;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: var(--s5);
    padding: var(--s7) var(--s5);
    text-align: center;
    color: var(--muted);
  }
  .locked p {
    margin: 0;
  }
</style>
