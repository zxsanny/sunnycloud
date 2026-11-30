<script lang="ts">
  // The entry of the v1.2 vault page (E-26/n01 builds the page itself). Only a build with SUNNYCLOUD_WEB_VAULT=1
  // resolves the /vault route to this file (vite.config.ts); v1.0 and v1.1 release builds never contain it.
  // Keep `data-vault-page` on the root element: the build-output check (tests/vault.test.ts) finds vault code by it.
  import { BrandMark, EmptyState } from '$lib/ui';
</script>

<main
  data-vault-page
  class="flex min-h-screen flex-col items-center justify-center gap-6 bg-surface p-6"
>
  <BrandMark />
  <EmptyState title="Vault">The vault page is built by E-26/n01.</EmptyState>
</main>
