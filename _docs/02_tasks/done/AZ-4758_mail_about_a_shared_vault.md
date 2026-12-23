---
loop: 23
branch: dev
---
# Mail about a shared vault

**Task**: AZ-4758_mail_about_a_shared_vault
**Name**: Mail about a shared vault
**Description**: When a vault is shared with a person, the server tells them by email, and tells the owner whether it did.
**Complexity**: 5 points
**Dependencies**: AZ-4711
**Component**: 06 sharing, 01 identity, 11 http_api, 16 web_app, deploy
**Tracker**: AZ-4758
**Epic**: none

## Problem
A person learns that a vault was shared with them only when they open the site (owner, 2026-12-23: "make sharing vaults also sending email regarding sharing").

## Acceptance Criteria
**AC-1**: A new share of a vault sends one plain-text mail to the member: who shared which vault, what they may do, the link, and that the passphrase comes from the owner. A role change, a file or a folder sends none.
**AC-2**: The share stands when the mail fails, and the Share dialog says whether the person was told. It never says why not.
**AC-3**: The address is the verified one of the member's last sign-in. No other user sees it, no log holds it, and it never identifies an account.
**AC-4**: An owner causes at most 20 mails an hour, and names in a mail cannot carry a link or a second line.
**AC-5**: Without a mail account nothing is sent or kept and everything works as before; a half-configured one stops the start, naming the missing key.

## Decision
Plain SMTP with the operator's own mail account (`_docs/04_deploy/share_mail_setup.md`), not a mail service's API: it works with any provider. The mail goes out inside the request, at most 10 seconds, so the owner sees the result and no queue is needed. The addresses were never stored, so a person gets mail only after their next sign-in.

## Out of scope
Mail about files and folders, retries, a switch for people who want no mail, HTML mail.
