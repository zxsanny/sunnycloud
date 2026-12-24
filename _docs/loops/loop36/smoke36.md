# Loop 36 smoke — upload links (AZ-4787 to AZ-4789)

LOCAL_URL: http://localhost:19600 (an acceptance stack of its own: `ACC_NAME=sunnycloud-acc36`, own data and ports; removed after the walk)
Branch: dev

The owner signed in through the mock provider, the visitor in browser contexts that never signed in; Chromium, the real server.
Script: `_docs/loops/loop36/smoke36.mjs`

## Agent walk (2026-12-24, 14/14 PASS)

- [x] The visitor sees the folder's name, the space left and the end of the link
- [x] The token is out of the address bar
- [x] A small and a large file (40 MB) arrive unchanged
- [x] A file whose name is taken replaces nothing: it arrives beside the other with a name of its own
- [x] An upload goes on by itself after lost requests
- [x] The page is closed in the middle: the browser keeps a record without the token
- [x] The link opened again and the same file picked: 28 of 48 blocks are sent, the rest was there
- [x] The visitor's page asks the server for nothing but the link and the server's limits
- [x] A phone-sized page works with the keyboard alone, without sideways scrolling
- [x] The version history says "Received through an upload link"
- [x] A revoke during an upload brings the "not available" page at once (34 ms)
- [x] Nothing of that upload is saved
- [x] The link stays closed
- [x] A link with a password takes files after the password

No token of a link is in the logs of the api, the worker or the web server of this stack.

## For the operator
N26 in `_docs/OPERATOR_TODO.md`: the nginx file on rig, before the first link is handed out.
