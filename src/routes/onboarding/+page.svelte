<script lang="ts">
  import { goto } from "$app/navigation";
  import { tokenSet, isAppError } from "$lib/api";

  let token = $state("");
  let busy = $state(false);
  let error = $state("");

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    error = "";
    busy = true;
    try {
      await tokenSet(token);
      goto("/", { replaceState: true });
    } catch (err) {
      error =
        isAppError(err) && err.kind === "tmdb"
          ? "TMDB didn't accept that token. Check you copied the whole thing."
          : isAppError(err) && err.kind === "network"
            ? "Couldn't reach TMDB. Check your connection and try again."
            : isAppError(err) && err.kind === "invalid_request"
              ? "Paste a token first."
              : "Patina couldn't save the token. Try again.";
    } finally {
      busy = false;
    }
  }
</script>

<main class="onboard">
  <div class="card">
    <p class="brand">PATINA</p>
    <h1 class="title">Connect TMDB</h1>
    <p class="lede">
      Patina reads titles, artwork and episode lists from The Movie Database. Paste your API Read Access Token or
      API key. It's kept in your system keyring and never leaves this computer except to talk to TMDB.
    </p>
    <form onsubmit={submit}>
      <label for="token">TMDB token or API key</label>
      <input
        id="token"
        bind:value={token}
        type="password"
        autocomplete="off"
        data-lpignore="true"
        spellcheck="false"
        placeholder="eyJhbGciOi…"
        aria-invalid={error ? "true" : undefined}
        aria-describedby={error ? "token-error" : "token-help"}
      />
      {#if error}
        <p id="token-error" class="error">{error}</p>
      {:else}
        <p id="token-help" class="help">Find it at themoviedb.org → Settings → API.</p>
      {/if}
      <button class="btn btn-play" type="submit" disabled={busy || !token.trim()}>
        {busy ? "Checking…" : "Connect"}
      </button>
    </form>
  </div>
</main>

<style>
  .onboard {
    min-height: 100vh;
    display: grid;
    place-items: center;
    padding: var(--s7) var(--s5);
  }
  .card {
    width: min(520px, 100%);
    padding: var(--s7);
    border-radius: var(--r-lg);
    background: linear-gradient(180deg, #16312a, var(--surface));
    border: 1px solid var(--line);
    box-shadow: var(--shadow-pop);
  }
  .brand {
    margin: 0 0 var(--s6);
    font-weight: 900;
    font-variation-settings: "wdth" var(--title-wdth);
    letter-spacing: 0.14em;
    font-size: 18px;
    color: var(--accent-hi);
  }
  .title {
    font-size: 52px;
  }
  .lede {
    margin: var(--s4) 0 var(--s6);
    color: var(--muted);
    max-width: 60ch;
  }
  form {
    display: grid;
    gap: var(--s2);
  }
  label {
    font-weight: 650;
    font-size: var(--fs-sm);
  }
  input {
    height: 46px;
    padding: 0 var(--s4);
    border-radius: var(--r-md);
    border: 1px solid var(--line);
    background: var(--bg);
    font-family: ui-monospace, monospace;
    font-size: var(--fs-sm);
    transition: border-color var(--t-fast) var(--ease);
  }
  input:focus {
    outline: none;
    border-color: var(--accent);
  }
  input[aria-invalid="true"] {
    border-color: var(--danger);
  }
  input::placeholder {
    color: var(--faint);
  }
  .help,
  .error {
    margin: 0 0 var(--s4);
    font-size: var(--fs-sm);
  }
  .help {
    color: var(--muted);
  }
  .error {
    color: var(--danger);
  }
  .btn {
    justify-self: start;
    padding: 0 28px;
  }
</style>
