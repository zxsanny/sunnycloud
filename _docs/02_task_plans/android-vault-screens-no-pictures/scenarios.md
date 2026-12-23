# Scenarios: Android vault screens make no picture (loop 11)

| # | actor / trigger / state | proposed behaviour | status | AC |
|---|---|---|---|---|
| 1 | person opens the Vault tab, vault open | names on screen; no screenshot, no recent-apps picture | confirmed | VNP-1 |
| 2 | person on the Vault tab, vault locked (unlock page with a passphrase field) | still secure: a typed passphrase may be visible | confirmed | VNP-1 (D1) |
| 3 | person switches to Backup or Settings, or signs out | screenshots work again | confirmed | VNP-2 |
