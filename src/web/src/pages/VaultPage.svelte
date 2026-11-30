<script lang="ts">
  // v1.0 placeholder of the vault route (16 §5): no vault code ships in v1.0. A build with SUNNYCLOUD_WEB_VAULT=1
  // routes /vault to the v1.2 vault page instead (VaultPageV12.svelte, vite.config.ts, E-26/c18).
  import { BrandMark, EmptyState } from '$lib/ui';
</script>

<main class="flex min-h-screen flex-col items-center justify-center gap-6 bg-surface p-6">
  <BrandMark />
  <EmptyState title="Vault">
    The vault is not available in this version. <a class="text-link underline" href="/"
      >Go to your files</a
    >.
  </EmptyState>
</main>
