<script lang="ts">
  import { toasts, dismiss } from "$lib/stores/toast.svelte";
  import Icon from "./Icon.svelte";
</script>

<div class="stack" role="status" aria-live="polite">
  {#each toasts as t (t.id)}
    <div class="toast" class:error={t.kind === "error"} role={t.kind === "error" ? "alert" : undefined}>
      <span>{t.message}</span>
      <button class="icon-btn" aria-label="Dismiss" onclick={() => dismiss(t.id)}><Icon name="close" /></button>
    </div>
  {/each}
</div>

<style>
  .stack {
    position: fixed;
    right: var(--s5);
    bottom: var(--s5);
    z-index: 80;
    display: grid;
    gap: var(--s2);
    width: min(380px, calc(100vw - 2 * var(--s5)));
  }
  .toast {
    display: flex;
    align-items: center;
    gap: var(--s3);
    padding: var(--s2) var(--s2) var(--s2) var(--s4);
    border-radius: var(--r-md);
    background: var(--raise-hi);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-card);
    font-size: var(--fs-sm);
    animation: in var(--t-slow) var(--ease);
  }
  .toast span {
    flex: 1;
  }
  .toast.error {
    border-color: rgba(240, 138, 122, 0.45);
  }
  .toast.error span::before {
    content: "";
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: var(--s2);
    border-radius: 50%;
    background: var(--danger);
    vertical-align: 1px;
  }
  .icon-btn {
    width: 30px;
    height: 30px;
  }
  .icon-btn :global(svg) {
    width: 16px;
    height: 16px;
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
