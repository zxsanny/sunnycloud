# Decisions — files context menu (loop 27)

| Decision | Label | Why | How to undo |
|---|---|---|---|
| Several entries or a folder download as one zip made in the browser | safe to accept unread | Same behaviour as the vault download (AZ-4759); no server change; no stored data | Replace `downloadZip` in `lib/transfer/downloads.svelte.ts` |
| A vault among several entries turns Share and Download off | safe to accept unread | A vault needs its passphrase told, and its files are encrypted; the same rule hides "Move to…" | The rules at the top of `pages/files/ContextMenu.svelte` |
| Open is off for several entries | safe to accept unread | The viewer and the editor show one file | The same place |
