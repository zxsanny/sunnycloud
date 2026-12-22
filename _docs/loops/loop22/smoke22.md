# Loop 22 smoke: lend a disk with one command (AZ-4757)

A throwaway local stack (server program of the live release `b07f19fb`, the new page), a real Caddy with `Caddyfile.rig` in front
(only address, certificate and API address changed), the command typed into a terminal. Script: `smoke22.mjs`.

## Agent walk (2026-12-22, 8/8 PASS)

- [x] The page shows one command, with the code in it
- [x] No right to use Docker: says what to do; nothing is created and the code stays usable
- [x] A half copied command is refused
- [x] Two answers (folder, size), then joined
- [x] The code is on no screen of the script and in no file afterwards
- [x] The page shows the computer as joined
- [x] `status` works from the lent folder
- [x] The code works once; a used one is refused at once

Also: `/lend/` answers 404 for a missing file and for the folder itself; the deploy step was run against a local folder.

Found by the walk and fixed: the script offered space that the 20 GiB kept free for the owner would never let it use; a refused code was
reported only after a minute; "cannot build the join" for an unreachable server.

Not covered: `https://drive.zxsanny.com` itself (needs a release); another computer than this one; the new "could not be reached" text
in a running container.
