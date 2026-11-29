<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";

  let {
    secs,
    label,
    name = null,
    onplay,
    oncancel,
  }: {
    secs: number;
    /** "S1 · E5". */
    label: string;
    name?: string | null;
    onplay: () => void;
    oncancel: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let left = $state(secs);

  onMount(() => {
    const tick = setInterval(() => {
      left -= 1;
      if (left <= 0) {
        clearInterval(tick);
        onplay();
      }
    }, 1000);
    return () => clearInterval(tick);
  });
</script>

<section class="card" aria-labelledby="next-h">
  <div class="text">
    <h2 id="next-h">Next episode in <span class="n">{left}s</span></h2>
    <p><span class="ep">{label}</span>{#if name}<span class="ename">{name}</span>{/if}</p>
  </div>
  <div class="actions">
    <button class="btn btn-play" type="button" onclick={onplay}><Icon name="play" />Play now</button>
    <button class="btn btn-quiet" type="button" onclick={oncancel}>Cancel</button>
  </div>
</section>

<style>
  .card {
    position: fixed;
    right: var(--s4);
    bottom: var(--s3);
    z-index: 10;
    height: 72px;
    max-width: calc(100vw - 2 * var(--s4));
    display: flex;
    align-items: center;
    gap: var(--s5);
    padding: 0 var(--s3) 0 var(--s4);
    border: 1px solid var(--line);
    border-radius: var(--r-lg);
    background: var(--panel-top);
    box-shadow: var(--shadow-card);
    animation: rise var(--t-slow) var(--ease);
  }
  .text {
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: var(--fs-md);
    font-weight: 700;
  }
  .n {
    color: var(--accent-hi);
  }
  p {
    margin: 2px 0 0;
    display: flex;
    gap: var(--s2);
    font-size: var(--fs-sm);
    color: var(--muted);
    white-space: nowrap;
  }
  .ep {
    color: var(--brass);
    font-weight: 700;
  }
  .ename {
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 28ch;
  }
  .actions {
    flex: none;
    display: flex;
    gap: var(--s2);
  }
  .actions .btn {
    height: 40px;
    padding: 0 var(--s4);
    font-size: var(--fs-sm);
  }
  .actions .btn :global(svg) {
    width: 18px;
    height: 18px;
  }
  @keyframes rise {
    from {
      transform: translateY(12px);
      opacity: 0;
    }
  }
</style>
