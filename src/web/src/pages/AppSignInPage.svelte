<script lang="ts">
  import { onMount } from 'svelte';
  import { api, isAppLevelError, type ProviderList } from '$lib/api';
  import {
    APP_SIGN_IN_PATH,
    appAddressOfCancel,
    beginAppLogin,
    describeLoginError,
    forgetAppAttempt,
    keepAppAttempt,
    keptAppAttempt,
    readAppAttempt,
  } from '$lib/auth';
  import { followExternal, navigate, route } from '$lib/router';
  import { Banner, Button, Skeleton } from '$lib/ui';
  import AuthLayout from './AuthLayout.svelte';
  import ProviderButtons from './ProviderButtons.svelte';

  // The app's own address wins over an attempt this tab still holds; a reload or a failed sign-in has only the latter.
  const opened = route.query.has('client');
  const attempt = opened ? readAppAttempt(route.query) : keptAppAttempt();
  const failure = describeLoginError(opened ? null : route.query.get('error'));

  let providers = $state<ProviderList | null>(null);
  let loadFailed = $state(false);
  let starting = $state<string | null>(null);
  let startFailed = $state(false);
  /** The browser blocks storage: the return page could not open the app, so no sign-in starts here. */
  let notKept = $state(false);

  // An iPhone app may offer Google or GitHub only beside Sign in with Apple (App Store rule 4.8; AC-19).
  const offered = $derived.by(() => {
    const all = providers?.providers ?? [];
    return attempt?.client !== 'ios' || all.some((provider) => provider.kind === 'apple')
      ? all
      : [];
  });

  async function load() {
    loadFailed = false;
    const list = await api.getAuthProviders();
    if (list.ok) providers = list.value;
    else loadFailed = true;
  }

  // Never by itself: a page or another app can open this address, so the user's tap starts the sign-in.
  async function start(provider: string) {
    if (attempt === null) return;
    starting = provider;
    startFailed = false;
    const outcome = await beginAppLogin(provider, attempt);
    if (outcome.ok) {
      followExternal(outcome.authorizationUrl);
      return;
    }
    starting = null;
    startFailed = outcome.error === null || !isAppLevelError(outcome.error);
  }

  function backToApp() {
    if (attempt === null) return;
    forgetAppAttempt();
    followExternal(appAddressOfCancel(attempt));
  }

  onMount(() => {
    if (attempt === null) {
      forgetAppAttempt();
      return;
    }
    if (!keepAppAttempt(attempt)) {
      notKept = true;
      return;
    }
    if (opened) navigate(APP_SIGN_IN_PATH, { replace: true });
    void load();
  });
</script>

<svelte:window
  onpageshow={(event) => {
    if (event.persisted) starting = null;
  }}
/>

<AuthLayout>
  <header class="flex flex-col gap-2">
    <h1 class="text-display">Sign in to the phone app</h1>
    <p class="text-small text-ink-2">
      This signs in the sunnycloud app on this phone. Afterwards you are back in the app.
    </p>
  </header>

  {#if attempt === null}
    <Banner variant="warning">
      <strong class="font-bold">This sign-in is not complete.</strong> Open the sunnycloud app and start
      the sign-in there again.
    </Banner>
  {:else}
    {#if failure}
      <Banner variant={failure.variant}>
        <strong class="font-bold">{failure.title}</strong>
        {failure.text}
      </Banner>
    {/if}
    {#if startFailed}
      <Banner variant="danger">
        <strong class="font-bold">Sign-in could not start.</strong> Try again. If it keeps happening,
        ask your administrator.
      </Banner>
    {/if}

    {#if notKept}
      <Banner variant="warning">
        <strong class="font-bold">This browser does not let the page remember the sign-in.</strong> Allow
        site data for this address, or open the sign-in in another browser, then start it in the app again.
      </Banner>
    {:else if loadFailed}
      <Banner variant="danger">
        <strong class="font-bold">Sign-in options could not be loaded.</strong>
        {#snippet action()}
          <Button size="sm" onclick={load}>Retry</Button>
        {/snippet}
      </Banner>
    {:else if providers === null}
      <div class="flex flex-col gap-3" aria-busy="true" aria-label="Loading sign-in options">
        <Skeleton class="h-12 w-full" />
        <Skeleton class="h-12 w-full" />
      </div>
    {:else if providers.setup_required}
      <Banner variant="warning">
        <strong class="font-bold">This server is not set up yet.</strong> Open its address in a browser,
        create the first account, then sign in here.
      </Banner>
    {:else if providers.providers.length === 0}
      <Banner variant="warning">
        <strong class="font-bold">No sign-in options are enabled.</strong> Ask your administrator to turn
        one on.
      </Banner>
    {:else if offered.length === 0}
      <Banner variant="warning">
        <strong class="font-bold">You cannot sign in on an iPhone with this server.</strong> Ask your
        administrator to turn on Sign in with Apple.
      </Banner>
    {:else}
      <ProviderButtons providers={offered} {starting} onpick={start} />
    {/if}

    <Button variant="ghost" block onclick={backToApp}>Back to the app</Button>
  {/if}
</AuthLayout>
