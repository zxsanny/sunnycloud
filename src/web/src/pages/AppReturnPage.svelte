<script lang="ts">
  import { onMount } from 'svelte';
  import { appAddress, forgetAppAttempt, keptAppAttempt } from '$lib/auth';
  import { followExternal, navigate, route } from '$lib/router';
  import { Banner, Button } from '$lib/ui';
  import AuthLayout from './AuthLayout.svelte';

  const code = route.query.get('code');
  const attempt = keptAppAttempt();
  const address = code && attempt ? appAddress(attempt, code) : null;

  onMount(() => {
    forgetAppAttempt();
    if (code) navigate(route.path, { replace: true });
    // A browser may refuse to open an app without a tap; the button is for that.
    if (address) followExternal(address);
  });
</script>

<AuthLayout>
  {#if address}
    <header class="flex flex-col gap-2">
      <h1 class="text-display">Return to the app</h1>
      <p class="text-small text-ink-2">
        The app finishes the sign-in. If it did not open by itself, tap the button.
      </p>
    </header>
    <Button variant="primary" size="lg" block onclick={() => followExternal(address)}>
      Return to the app
    </Button>
  {:else}
    <header><h1 class="text-display">Return to the app</h1></header>
    <Banner variant="warning">
      <strong class="font-bold">This sign-in has ended.</strong> Open the sunnycloud app. If it does not
      show you as signed in, start the sign-in there again.
    </Banner>
  {/if}
</AuthLayout>
