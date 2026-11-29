<script lang="ts">
  // v1.0 placeholder of the vault route (16 §5): no vault code ships in v1.0. The page itself and the build flag that
  // switches the route to it belong to E-26/c18 (AZ-3948).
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
