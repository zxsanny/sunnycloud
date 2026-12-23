<script lang="ts">
  import { Banner, Button } from '$lib/ui';
  import { vault } from '$lib/vault';
</script>

<section class="mx-auto mt-6 flex w-full max-w-[560px] flex-col gap-5">
  <Banner variant="danger">
    <h1 class="text-h3">This is not “{vault.name}” as you opened it here before</h1>
    <p>
      The server now offers an older copy of it, or a different one. Your passphrase was not tried
      on it.
    </p>
  </Banner>
  <p>
    If you did not expect this, stop here and ask the person who runs the server. An old copy could
    still accept a passphrase that you have changed.
  </p>
  <p>It is expected after the server was restored from a backup.</p>
  <div>
    <Button variant="danger-ghost" onclick={() => vault.accept()}
      >The server was restored from a backup</Button
    >
  </div>
</section>
