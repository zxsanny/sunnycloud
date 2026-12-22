<script lang="ts">
  import { navigate } from '$lib/router';
  import { Banner, Button } from '$lib/ui';
  import { vault } from '$lib/vault';
</script>

<!-- Calmer than ReplacedVault: a vault made in another browser is the usual reason. -->
<section class="mx-auto mt-6 flex w-full max-w-[560px] flex-col gap-5">
  <h1 class="text-h1">This browser has not opened “{vault.name}” before</h1>
  <p>
    That is normal when you made this vault in another browser or on another device, or cleared this
    browser's data.
  </p>
  <Banner variant="warning">
    <strong class="font-bold">If you have opened it here before, stop.</strong> The server may be offering
    a different vault under the same name. Ask the person who runs the server.
  </Banner>
  <div class="flex flex-wrap gap-3">
    <Button variant="primary" onclick={() => vault.accept()}>It is my vault</Button>
    <Button variant="ghost" onclick={() => navigate('/vaults')}>Back to the vaults</Button>
  </div>
</section>
