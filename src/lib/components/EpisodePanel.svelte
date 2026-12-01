<script lang="ts">
  import type { SeasonSummary } from "$lib/api";
  import EpisodeList from "./EpisodeList.svelte";
  import Icon from "./Icon.svelte";

  let {
    id,
    title,
    seasons,
    current,
    top,
    bottom,
    width,
    onpick,
    onclose,
    el = $bindable(),
  }: {
    id: number;
    title: string;
    seasons: SeasonSummary[];
    current: { season: number; episode: number } | null;
    /** CSS px kept clear above and below (player bar, auto-next strip). */
    top: number;
    bottom: number;
    width: number;
    onpick: (season: number, episode: number) => void;
    onclose: () => void;
    el?: HTMLElement;
  } = $props();
</script>

<aside bind:this={el} class="panel" aria-label="Episodes" style:top="{top}px" style:bottom="{bottom}px" style:width="{width}px">
  <div class="head">
    <span class="name">{title}</span>
    <button class="icon-btn" type="button" aria-label="Close episodes" onclick={onclose}><Icon name="close" /></button>
  </div>
  <div class="scroll">
    <EpisodeList {id} {seasons} resume={undefined} {current} {onpick} compact />
  </div>
</aside>

<style>
  .panel {
    position: fixed;
    right: 0;
    z-index: 11;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-left: 1px solid var(--line);
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: var(--s3) var(--s2) var(--s2) var(--s4);
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
    font-size: var(--fs-sm);
    font-weight: 700;
  }
  .head .icon-btn {
    margin-left: auto;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
</style>
