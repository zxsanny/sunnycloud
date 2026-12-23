# Mail about a shared vault: setup (operator, AZ-4758)

When a vault is shared with a person, the server can tell them by email. It needs one mail account to send from. Without
it nothing is sent and everything else works as before.

Any mail account that offers SMTP with a password works. With Gmail:

1. The Google account needs 2-step verification. Then open https://myaccount.google.com/apppasswords, make an app password
   named `sunnycloud`, and keep the 16 letters on screen until step 3. The mails come from this address.

2. On rig, add to `/azaion/sunnycloud/shared/.env`:

   ```
   SUNNYCLOUD_SMTP_HOST=smtp.gmail.com
   SUNNYCLOUD_SMTP_USERNAME=<the Gmail address>
   ```

   Port 465 is the default. `SUNNYCLOUD_MAIL_FROM` is only needed when the sender is not the user name.

3. The password goes into a file, typed at a hidden prompt (Gmail shows it with spaces; they are removed):

   ```bash
   ssh rig
   ```

   ```bash
   cd /azaion/sunnycloud/shared/secrets && read -rsp 'App password: ' v && rm -f smtp_password && printf '%s' "${v// /}" > smtp_password && echo && unset v && chmod 0444 smtp_password && ls -l smtp_password
   ```

4. The api container reads both at its next start (the next deploy).

All three (host, user name, password) or none: with only some of them the server refuses to start and names the missing one.

What happens then: each person's verified address is stored at their next sign-in, so a person who has not signed in since
gets no mail, and the owner is told so in the Share dialog. An owner can cause at most 20 mails an hour. A mail holds the
names of the owner and the vault and a link to this site, never the passphrase.
