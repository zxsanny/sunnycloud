<script lang="ts">
  import DocumentLayout from './DocumentLayout.svelte';

  // Public: Google's consent screen links here (_docs/04_deploy/google_drive_import_setup.md). Every sentence states what
  // the server does; a change of what is read, kept or passed on changes this text and its date.
  const host = globalThis.location.host;
</script>

<DocumentLayout title="Privacy policy" updated="23 December 2026">
  <p class="text-body">
    sunnycloud is a private file storage service. This policy covers the sunnycloud server at
    <strong class="font-bold">{host}</strong>, its web app and the apps that connect to it. “We”
    means the person who runs this server.
  </p>

  <section class="flex flex-col gap-3" aria-labelledby="google-h">
    <h2 id="google-h" class="text-h2">Google Drive import</h2>
    <p class="text-body">
      The import is optional and starts only when you connect your Google account.
    </p>
    <h3 class="text-h3">What is read</h3>
    <ul class="flex list-disc flex-col gap-2 pl-5 text-body">
      <li>The email address of the Google account you connect.</li>
      <li>
        The names, folders, sizes and dates of the files in your Google Drive, and the contents of
        the files you choose to import. If you include them, this covers files others shared with
        you.
      </li>
      <li>
        Access is read-only (Google’s <code class="font-code text-small">drive.readonly</code> permission).
        sunnycloud cannot change or delete anything in your Google Drive.
      </li>
    </ul>
    <h3 class="text-h3">What it is used for</h3>
    <p class="text-body">
      Only to copy your files into your own sunnycloud account and, if you leave “Keep in sync” on,
      to keep those copies up to date. Nothing else.
    </p>
    <h3 class="text-h3">What is kept</h3>
    <ul class="flex list-disc flex-col gap-2 pl-5 text-body">
      <li>The copied files, in your account, encrypted on the server’s disk.</li>
      <li>
        The key Google gives us to read your Drive, encrypted. It is never shown to anyone and never
        sent to your browser.
      </li>
      <li>
        The connected email address, and a record of what was copied (file names, folders, sizes,
        dates and Google’s file numbers), so that the next import copies only what changed.
      </li>
    </ul>
    <h3 class="text-h3">What is never done with it</h3>
    <ul class="flex list-disc flex-col gap-2 pl-5 text-body">
      <li>It is not sold, and not used for advertising.</li>
      <li>
        It is not given to anyone else, unless you share a copied file yourself or the law requires
        it.
      </li>
      <li>
        It is not used to develop, improve or train AI or machine learning models. This includes all
        data received from Google Workspace APIs.
      </li>
      <li>
        Nobody reads it, except with your permission for specific files, to investigate a security
        problem or abuse, or where the law requires it.
      </li>
    </ul>
    <p class="text-body">
      sunnycloud’s use and transfer of information received from Google APIs adheres to the Google
      API Services User Data Policy (<span class="break-all"
        >developers.google.com/terms/api-services-user-data-policy</span
      >), including the Limited Use requirements.
    </p>
    <h3 class="text-h3">How to stop it</h3>
    <p class="text-body">
      Press Disconnect on the “Import from Google Drive” page. The stored key is deleted at once and
      Google is asked to cancel it. You can also remove the access in your Google account, at
      myaccount.google.com/connections. The files already copied stay in your account until you
      delete them; the record of what was copied stays until you delete the account.
    </p>
  </section>

  <section class="flex flex-col gap-3" aria-labelledby="account-h">
    <h2 id="account-h" class="text-h2">Your account and your files</h2>
    <ul class="flex list-disc flex-col gap-2 pl-5 text-body">
      <li>
        <strong class="font-bold">Sign-in:</strong> the service you sign in with, such as Google, tells
        us your account number there, your name and your email address. We never see your password. We
        keep the email address to tell you when somebody shares a vault with you. The mail goes out through
        this server’s mail provider. Other people here never see your address.
      </li>
      <li>
        <strong class="font-bold">Your name:</strong> other people with an account here can find you by
        the name of your account when they want to share a file with you.
      </li>
      <li>
        <strong class="font-bold">Devices and sessions:</strong> the name or type of the device or browser,
        its IP address and the times it signed in and was last used, so that you can see and end them.
      </li>
      <li>
        <strong class="font-bold">Your files:</strong> encrypted on the server’s disk. File names, sizes
        and dates are kept in the server’s database. The server holds the keys, except for files in a
        vault, which only your vault passphrase or recovery key opens.
      </li>
      <li>
        <strong class="font-bold">Security log:</strong> sign-ins, sharing, connecting Google Drive and
        similar events, with IP addresses, normally for one year. The administrators of the server can
        read it, without file names.
      </li>
      <li>
        <strong class="font-bold">Cookies and browser storage:</strong> only what keeps you signed in,
        protects the sign-in and remembers your display choices. No advertising and no tracking.
      </li>
    </ul>
  </section>

  <section class="flex flex-col gap-3" aria-labelledby="others-h">
    <h2 id="others-h" class="text-h2">Who else is involved</h2>
    <p class="text-body">
      The people and links you share files with can see those files. If a network provider such as
      Cloudflare stands in front of the server, as it does for drive.zxsanny.com, your traffic
      passes through it on the way. We do not sell your data or give it to anyone else, unless the
      law requires it.
    </p>
    <p class="text-body">
      Members can lend disk space of their own computers to this server. Those computers keep second
      copies of files, encrypted: the key stays on the server, so nobody can read the files there or
      see their names or whose they are.
    </p>
  </section>

  <section class="flex flex-col gap-3" aria-labelledby="delete-h">
    <h2 id="delete-h" class="text-h2">Deleting your data</h2>
    <ul class="flex list-disc flex-col gap-2 pl-5 text-body">
      <li>
        Deleted files stay in your Trash, normally for 30 days, and are then removed. You can remove
        them for good earlier.
      </li>
      <li>
        “Delete account” on the Account page removes your files, links, devices, sessions and the
        Google Drive connection, normally within 15 minutes.
      </li>
      <li>
        Encrypted copies on computers members lend are asked to be erased: 30 days after a file is
        removed for good, or at once when an account is deleted. A computer that is off does it when
        it is next on. We cannot force a computer that never comes back, but it cannot read what it
        holds.
      </li>
      <li>
        The security log keeps its entries for the time above, under an account number and without
        your name. Older server backups can still contain deleted data until those backups are
        removed.
      </li>
    </ul>
  </section>

  <section class="flex flex-col gap-3" aria-labelledby="contact-h">
    <h2 id="contact-h" class="text-h2">Questions and changes</h2>
    <p class="text-body">
      Write to the person who runs this server. Google shows their contact address when you connect
      your account: select the app’s name on Google’s consent screen. When this policy changes, the
      new text and its date appear on this page. See also the
      <a class="text-link underline" href="/terms">terms of service</a>.
    </p>
  </section>
</DocumentLayout>
