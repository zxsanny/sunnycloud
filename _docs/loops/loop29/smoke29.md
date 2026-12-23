# Loop 29 smoke — several people edit a Word document (AZ-4775 to AZ-4777)

Branch: claude/word-editor-4c95f9. An acceptance stack of its own (`ACC_NAME=sunnycloud-wd`, port 18860), removed after the walk.
Two people of the mock sign-in in Chromium, the real server and the real Office process; the second person through a share.

## Agent walk (2026-12-23, all PASS)

- [x] A double click opens the document as pages, for the owner and for the person it is shared with
- [x] Both type at once, in two languages, and end with the same text; italic from the toolbar
- [x] The saved file has both edits; no part of the original is gone, and only `word/document.xml` differs
- [x] The API is stopped while one person types: the page says so, and nothing is lost or doubled after the start
- [x] An edit that cannot be saved (a link over a tracked change, sent by a raw client, for the page does not offer it) is told after 5 s
- [x] After its undo the document is saved. It took 30 s in the walk; since then the room tries 5 s after the next edit (unit test)
- [x] The site's security policy held and nothing was asked of another host. The first walk found pictures blocked; repaired, walked again

Earlier, against the real Word engine without the rest of the server: own-only undo, lists, alignment, links, paste, tables, input methods, emoji,
a phone-sized window, the dark theme.

Opening the sample document took 12 to 27 s on a machine with a load of 45 to 97; not measured on a quiet one.

Not checked: Microsoft Word itself, Safari, Firefox, a real phone, and Caddy in front of the server.
