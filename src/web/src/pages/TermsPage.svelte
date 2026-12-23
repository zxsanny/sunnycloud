<script lang="ts">
  import DocumentLayout from './DocumentLayout.svelte';

  // Public: Google's consent screen links here (_docs/04_deploy/google_drive_import_setup.md).
  const host = globalThis.location.host;
</script>

<DocumentLayout title="Terms of service" updated="21 December 2026">
  <p class="text-body">
    These terms cover the sunnycloud server at <strong class="font-bold">{host}</strong>, a private
    file storage service. “We” means the person who runs this server. By using it you accept these
    terms.
  </p>
  <ul class="flex list-disc flex-col gap-3 pl-5 text-body">
    <li>
      <strong class="font-bold">Your files stay yours.</strong> We store and process them only to
      provide the service to you, as the
      <a class="text-link underline" href="/privacy">privacy policy</a> says.
    </li>
    <li>
      <strong class="font-bold">Use it lawfully.</strong> Do not store or share anything illegal or anything
      you have no right to, and do not try to break into the server or other people’s accounts.
    </li>
    <li>
      <strong class="font-bold">Look after your access.</strong> Keep your sign-in account and your devices
      safe. A lost vault passphrase and recovery key cannot be replaced: the vault’s files are then lost.
    </li>
    <li>
      <strong class="font-bold">Keep your own copy.</strong> The service is provided as it is, without
      a guarantee that it is always available or that no data is ever lost. As far as the law allows,
      we are not liable for such a loss.
    </li>
    <li>
      <strong class="font-bold">Limits and closing.</strong> Accounts have a storage limit. We may close
      an account that breaks these terms, and may change or end the service.
    </li>
    <li>
      <strong class="font-bold">Leave any time.</strong> Download your files, then use “Delete account”
      on the Account page.
    </li>
  </ul>
  <p class="text-body">When these terms change, the new text and its date appear on this page.</p>
</DocumentLayout>
