# Google Drive import: Google Cloud setup (operator, N21)

What the server needs from Google before a person can connect their Drive (epic AZ-4721). About 15 minutes in the
Google Cloud console, then two files on rig. Nothing here is pasted into chat or git.

The server reads the two files from AZ-4722 on (`deploy/compose.yml` mounts them into the api service). Both filled: the
import is on, and `sunnycloud doctor` names the redirect URI Google must list (check `google_drive_import`). Both empty
or absent: it is off, and its routes answer 404 `feature_off`. Only one filled: the server refuses to start, naming the
other file.

## In the Google Cloud console (console.cloud.google.com)

1. **Pick the project.** Use the project that already holds the sign-in client (the one whose ID is the server's
   `oidc_client_id`). The project picker is at the top left. One project keeps one consent screen and one app name.

2. **Turn the Drive API on.** Menu → APIs & Services → Library → search "Google Drive API" → **Enable**.

3. **Branding** (menu → Google Auth Platform → Branding):
   - App name: `sunnycloud`; user support email: yours. Leave the logo empty: a logo
     makes Google ask for verification.
   - App home page: `https://drive.zxsanny.com`.
   - Privacy policy link: `https://drive.zxsanny.com/privacy`; terms of service link:
     `https://drive.zxsanny.com/terms` (public pages of the web app, `src/web/src/pages/PrivacyPage.svelte` and
     `TermsPage.svelte`). Google requires the three links of every external app in production
     (support.google.com/cloud/answer/15549049); with them empty, **Publish app** in step 4 stayed greyed out
     (seen 2026-12-21). When the import reads, keeps or passes on something new, change the privacy page and its date.
   - Authorized domains: `zxsanny.com`.
   - Developer contact email: yours. **Save.**

4. **Audience** (Google Auth Platform → Audience):
   - User type: **External**.
   - Publishing status: press **Publish app** so it reads **In production**. Do not leave it in Testing: in Testing,
     Google ends every Drive token after 7 days, so "Keep in sync" would stop each week and people would have to
     reconnect.
   - In production but not verified, people see "Google hasn't verified this app" (they click Advanced → Go to
     sunnycloud) and at most 100 people in total can connect. Fine for you and family.

5. **Data access** (Google Auth Platform → Data Access → Add or remove scopes):
   - Tick `.../auth/drive.readonly` ("See and download all your Google Drive files"). Google lists it as a
     **restricted** scope; that is what causes the warning and the 100-person limit above.
   - `openid` and `.../auth/userinfo.email` are added by default with sign-in; keep them. **Update**, then **Save**.

6. **The client** (Google Auth Platform → Clients → **Create client**):
   - Application type: **Web application**. Name: `sunnycloud Drive import` (a client of its own, so the sign-in
     client and its secret are not touched).
   - Authorized redirect URIs → **Add URI**: `https://drive.zxsanny.com/api/v1/imports/google-drive/callback`
   - **Create.** Google shows the client ID and client secret **once**: press **Download JSON** and keep the file
     somewhere private until step 7, then delete it.

## On rig

7. **Put the two values into files**, typed at hidden prompts so they reach neither the screen nor the shell history:

   ```bash
   ssh rig
   ```

   ```bash
   cd /azaion/sunnycloud/shared/secrets && read -rsp 'Client ID: ' v && printf '%s' "$v" > google_drive_client_id && echo && read -rsp 'Client secret: ' v && printf '%s' "$v" > google_drive_client_secret && echo && unset v && chmod 0444 google_drive_client_id google_drive_client_secret && ls -l google_drive_*
   ```

   The folder is `0700` and the files `0444`, as `provider_oidc_client_secret` beside them (the api container's user
   must read them). Tell the agent when done: it checks the two file names exist (never their contents) and closes N21.

## Later: more than 100 people

To lift the warning and the limit, Google must verify the app for the restricted scope (Google Auth Platform →
Verification Center): a demo video of the consent and of how the data is used, and a yearly
third-party security assessment (CASA) that costs money. Only needed for public use; decide when it comes up.
