# Loop 18 smoke — files that live only on lent computers (AZ-4746 to AZ-4752)

LOCAL_URL: https://172.17.0.1:19200 (a second acceptance stack: `ACC_NAME=sunnycloud-acc14`, fresh database, no default quota)
Branch: dev

Two people, each with a lent computer: containers on this machine, made from the packed setup file as a person would.
The server's space limit of 85 MiB plays the nearly full disk; a file's age and a day of contact are set in the database.

Script: `_docs/loops/loop18/smoke18.mjs`.

## Agent walk (2026-12-22, 12/12 PASS)

- [x] Computers of two people hold proven copies of both files
- [x] With the disk nearly full the large old file leaves the server, the recent one stays
- [x] A piece from the middle comes from a lent computer; first bytes after 36 ms on this machine
- [x] The whole file downloads unchanged (60 MiB, same SHA-256)
- [x] With one computer off it still downloads
- [x] With both off the answer says so, and is not an error of the server
- [x] The page says where the file is; both copies still count
- [x] Back on, it opens again
- [x] Both computers make the shared space larger (68 MB → 5.4 GB); the page says what lies only on them
- [x] A removed computer gives the file back first
- [x] Then it erases every copy and its token
- [x] Nothing is marked damaged or moved, no page raised an error

Found by the walk and fixed: Caddy did not pass the reading connection (502), nor the replication tunnel of data servers.

Not covered: lent computers in other homes; the speed there is that of their upload line.

## For the operator

Nothing.
