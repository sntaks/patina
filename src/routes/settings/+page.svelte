<script lang="ts">
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { cacheClear, settingsGet, settingsSet, tokenClear, tokenSet, tokenStatus, type PlayMode, type Settings } from "$lib/api";
  import Icon from "$lib/components/Icon.svelte";
  import { formatBytes } from "$lib/format";
  import { providerLabel } from "$lib/providers";
  import { toastError } from "$lib/stores/toast.svelte";
  import { tokenErrorMessage } from "$lib/tokenError";

  const AUTO_NEXT = [0, 5, 10, 15];
  const MODES: [PlayMode, string][] = [
    ["embedded", "Built-in player"],
    ["external", "Open in browser"],
  ];

  let settings = $state<Settings | null>(null);
  let loadFailed = $state(false);
  let connected = $state<boolean | null>(null);

  let token = $state("");
  let tokenBusy = $state(false);
  let tokenError = $state("");
  let confirming = $state(false);
  let disconnecting = $state(false);

  let saved = $state<"playback" | "home" | null>(null);
  let savedTimer: ReturnType<typeof setTimeout> | undefined;

  let clearing = $state(false);
  let freed = $state<string | null>(null);

  const autoNextOptions = $derived(
    settings && !AUTO_NEXT.includes(settings.auto_next_secs)
      ? [...AUTO_NEXT, settings.auto_next_secs].sort((a, b) => a - b)
      : AUTO_NEXT,
  );

  onMount(() => {
    settingsGet()
      .then((s) => ((settings = s), (confirmed = s)))
      .catch((e) => {
        loadFailed = true;
        toastError(e);
      });
    tokenStatus()
      .then((ok) => (connected = ok))
      .catch(toastError);
    return () => clearTimeout(savedTimer);
  });

  // Saves run one at a time. `confirmed` is the last state the backend accepted.
  let confirmed: Settings | null = null;
  let queue: Promise<void> = Promise.resolve();

  function save(patch: Partial<Settings>, section: "playback" | "home") {
    if (!settings) return;
    settings = { ...settings, ...patch };
    queue = queue.then(async () => {
      const base = confirmed ?? settings!;
      const next = { ...base, ...patch };
      try {
        await settingsSet(next);
        confirmed = next;
        saved = section;
        clearTimeout(savedTimer);
        savedTimer = setTimeout(() => (saved = null), 1500);
      } catch (e) {
        // Roll back only the fields this save changed, and only if nothing newer touched them.
        const cur = settings as Settings;
        const back: Partial<Settings> = {};
        for (const k of Object.keys(patch) as (keyof Settings)[]) {
          if (JSON.stringify(cur[k]) === JSON.stringify(patch[k])) (back as Record<string, unknown>)[k] = base[k];
        }
        settings = { ...cur, ...back };
        toastError(e);
      }
    });
  }

  function move(index: number, by: -1 | 1) {
    if (!settings) return;
    const order = [...settings.provider_order];
    [order[index], order[index + by]] = [order[index + by], order[index]];
    save({ provider_order: order }, "playback");
  }

  async function replaceToken(e: SubmitEvent) {
    e.preventDefault();
    tokenError = "";
    tokenBusy = true;
    try {
      await tokenSet(token);
      token = "";
      connected = true;
    } catch (err) {
      tokenError = tokenErrorMessage(err);
    } finally {
      tokenBusy = false;
    }
  }

  async function disconnect() {
    disconnecting = true;
    try {
      await tokenClear();
      await goto("/onboarding", { replaceState: true });
    } catch (e) {
      toastError(e);
      confirming = false;
    } finally {
      disconnecting = false;
    }
  }

  async function clearCache() {
    clearing = true;
    freed = null;
    try {
      freed = `Freed ${formatBytes(await cacheClear())}`;
    } catch (e) {
      toastError(e);
    } finally {
      clearing = false;
    }
  }
</script>

<main>
  <h1 class="title">Settings</h1>

  <section aria-labelledby="h-tmdb">
    <div class="head"><h2 id="h-tmdb">TMDB</h2></div>
    <p class="status">
      <span class="dot" class:on={connected === true} aria-hidden="true"></span>
      {connected === null ? "Checking…" : connected ? "Connected" : "Not connected"}
    </p>
    <form onsubmit={replaceToken}>
      <label for="token">Replace token</label>
      <div class="row">
        <input
          id="token"
          bind:value={token}
          type="password"
          autocomplete="off"
          data-lpignore="true"
          spellcheck="false"
          placeholder="New TMDB token or API key"
          aria-invalid={tokenError ? "true" : undefined}
          aria-describedby={tokenError ? "token-error" : undefined}
        />
        <button class="btn btn-play" type="submit" disabled={tokenBusy || !token.trim()}>
          {tokenBusy ? "Checking…" : "Save"}
        </button>
      </div>
      {#if tokenError}<p id="token-error" class="error">{tokenError}</p>{/if}
    </form>
    <div class="row disconnect">
      {#if confirming}
        <span id="disc-q">Disconnect TMDB and remove the saved token?</span>
        <button class="btn btn-danger" onclick={disconnect} disabled={disconnecting} aria-describedby="disc-q">
          Yes, disconnect
        </button>
        <button class="btn btn-quiet" onclick={() => (confirming = false)} disabled={disconnecting}>Cancel</button>
      {:else}
        <button class="btn btn-quiet" onclick={() => (confirming = true)}>Disconnect</button>
      {/if}
    </div>
  </section>

  {#if settings}
    <section aria-labelledby="h-play">
      <div class="head">
        <h2 id="h-play">Playback</h2>
        <span class="saved" class:show={saved === "playback"} role="status">{saved === "playback" ? "Saved" : ""}</span>
      </div>

      <div class="field">
        <label for="provider">Default provider</label>
        <select
          id="provider"
          value={settings.default_provider}
          onchange={(e) => save({ default_provider: e.currentTarget.value }, "playback")}
        >
          {#each settings.provider_order as key (key)}
            <option value={key}>{providerLabel(key)}</option>
          {/each}
        </select>
      </div>

      <div class="field">
        <span class="label" id="order-l">Provider order</span>
        <ol class="order" aria-labelledby="order-l">
          {#each settings.provider_order as key, i (key)}
            <li>
              <span class="rank" aria-hidden="true">{i + 1}</span>
              <span class="name">{providerLabel(key)}</span>
              <button
                class="icon-btn"
                aria-label="Move {providerLabel(key)} up"
                disabled={i === 0}
                onclick={() => move(i, -1)}
              >
                <Icon name="up" />
              </button>
              <button
                class="icon-btn"
                aria-label="Move {providerLabel(key)} down"
                disabled={i === settings.provider_order.length - 1}
                onclick={() => move(i, 1)}
              >
                <Icon name="down" />
              </button>
            </li>
          {/each}
        </ol>
      </div>

      <fieldset class="field">
        <legend class="label">Play mode</legend>
        <div class="radios">
          {#each MODES as [mode, label] (mode)}
            <label class="radio">
              <input
                type="radio"
                name="play-mode"
                value={mode}
                checked={settings.play_mode === mode}
                onchange={() => save({ play_mode: mode }, "playback")}
              />
              <span>{label}</span>
            </label>
          {/each}
        </div>
      </fieldset>

      <div class="field">
        <label for="auto-next">Auto-next countdown</label>
        <select
          id="auto-next"
          value={String(settings.auto_next_secs)}
          onchange={(e) => save({ auto_next_secs: Number(e.currentTarget.value) }, "playback")}
        >
          {#each autoNextOptions as secs (secs)}
            <option value={String(secs)}>{secs === 0 ? "Off" : `${secs} s`}</option>
          {/each}
        </select>
      </div>
    </section>

    <section aria-labelledby="h-home">
      <div class="head">
        <h2 id="h-home">Home</h2>
        <span class="saved" class:show={saved === "home"} role="status">{saved === "home" ? "Saved" : ""}</span>
      </div>
      <label class="switch">
        <input
          type="checkbox"
          role="switch"
          checked={settings.hero_trailer}
          onchange={(e) => save({ hero_trailer: e.currentTarget.checked }, "home")}
        />
        <span class="track" aria-hidden="true"><span class="knob"></span></span>
        <span>Play trailers in the hero</span>
      </label>
    </section>
  {:else if loadFailed}
    <p class="error">Couldn't load your settings. Reopen this page to try again.</p>
  {/if}

  <section aria-labelledby="h-storage">
    <div class="head"><h2 id="h-storage">Storage</h2></div>
    <div class="row">
      <button class="btn btn-quiet" onclick={clearCache} disabled={clearing}>
        {clearing ? "Clearing…" : "Clear cache"}
      </button>
      <span class="freed" role="status">{freed ?? ""}</span>
    </div>
  </section>
</main>

<style>
  main {
    max-width: 720px;
    margin: 0 auto;
    padding: calc(var(--nav-h) + var(--s6)) var(--s5) 96px;
  }
  h1 {
    font-size: var(--fs-xl);
    margin-bottom: var(--s6);
  }
  section {
    padding: var(--s5) 0 var(--s6);
    border-top: 1px solid var(--line);
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: var(--s3);
    margin-bottom: var(--s4);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-lg);
    font-weight: 700;
    color: var(--brass);
  }
  .saved {
    font-size: var(--fs-sm);
    color: var(--accent-hi);
    opacity: 0;
    transition: opacity var(--t-med) var(--ease);
  }
  .saved.show {
    opacity: 1;
  }
  .status {
    display: flex;
    align-items: center;
    gap: var(--s2);
    margin: 0 0 var(--s5);
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: var(--r-pill);
    background: var(--faint);
  }
  .dot.on {
    background: var(--accent);
  }
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--s3);
  }
  .disconnect {
    margin-top: var(--s5);
  }
  form {
    display: grid;
    gap: var(--s2);
  }
  label,
  .label {
    font-weight: 650;
    font-size: var(--fs-sm);
    padding: 0;
  }
  input[type="password"] {
    flex: 1 1 280px;
    height: 46px;
    padding: 0 var(--s4);
    border-radius: var(--r-md);
    border: 1px solid var(--line);
    background: var(--bg);
    font-family: ui-monospace, monospace;
    font-size: var(--fs-sm);
    transition: border-color var(--t-fast) var(--ease);
  }
  input[type="password"]:focus {
    outline: none;
    border-color: var(--accent);
  }
  input[type="password"][aria-invalid="true"] {
    border-color: var(--danger);
  }
  input::placeholder {
    color: var(--faint);
  }
  .error {
    margin: 0;
    font-size: var(--fs-sm);
    color: var(--danger);
  }
  .btn {
    height: 42px;
    padding: 0 var(--s5);
    font-size: var(--fs-md);
  }
  .btn-danger {
    background: var(--danger);
    color: #2a0e09;
  }
  .btn-danger:hover:not(:disabled) {
    filter: brightness(1.08);
  }
  .field {
    display: grid;
    gap: var(--s2);
    margin: 0 0 var(--s5);
    padding: 0;
    border: 0;
    min-width: 0;
  }
  select {
    justify-self: start;
    min-width: 240px;
    height: 42px;
    padding: 0 var(--s3);
    border-radius: var(--r-md);
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--text);
  }
  select:focus-visible {
    border-color: var(--accent);
  }
  .order {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--s1);
  }
  .order li {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: var(--s1) var(--s2) var(--s1) var(--s4);
    border: 1px solid var(--line);
    border-radius: var(--r-md);
    background: var(--surface);
  }
  .rank {
    width: 18px;
    color: var(--faint);
    font-size: var(--fs-sm);
  }
  .name {
    flex: 1;
  }
  .icon-btn:disabled {
    opacity: 0.3;
    cursor: default;
  }
  .icon-btn:disabled:hover {
    background: none;
  }
  .radios {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s5);
  }
  .radio {
    display: inline-flex;
    align-items: center;
    gap: var(--s2);
    font-weight: 500;
    font-size: var(--fs-md);
    cursor: pointer;
  }
  .radio input {
    accent-color: var(--accent);
    width: 18px;
    height: 18px;
    margin: 0;
  }
  .switch {
    display: inline-flex;
    align-items: center;
    gap: var(--s3);
    font-weight: 500;
    font-size: var(--fs-md);
    cursor: pointer;
    position: relative;
  }
  .switch input {
    position: absolute;
    opacity: 0;
    width: 44px;
    height: 24px;
    margin: 0;
    cursor: pointer;
  }
  .track {
    flex: none;
    width: 44px;
    height: 24px;
    border-radius: var(--r-pill);
    background: var(--raise-hi);
    padding: 3px;
    transition: background-color var(--t-med) var(--ease);
  }
  .knob {
    display: block;
    width: 18px;
    height: 18px;
    border-radius: var(--r-pill);
    background: var(--text);
    transition: transform var(--t-med) var(--ease);
  }
  .switch input:checked + .track {
    background: var(--accent);
  }
  .switch input:checked + .track .knob {
    transform: translateX(20px);
    background: var(--accent-ink);
  }
  .switch input:focus-visible + .track {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }
  .freed {
    color: var(--muted);
    font-size: var(--fs-sm);
  }
</style>
