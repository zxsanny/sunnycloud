# Loop 14 smoke — a computer of a member keeps encrypted copies (AZ-4739 to AZ-4745)

LOCAL_URL: https://172.17.0.1:19200 (a second acceptance stack: `ACC_NAME=sunnycloud-acc14`, own data, target and ports, fresh database)
Branch: dev

The lent computer was a container on this machine, made from the packed setup file with `storage-machine.sh join`, as a person would.
It takes real https only, so the stack had a certificate of a small CA of its own, and the program's image trusted that CA.

Script: `_docs/loops/loop14/smoke14.mjs` (a real browser for the pages, the real package for the computer).

## Agent walk (2026-12-22, 9/9 PASS)

- [x] The Account page shows a code once and the command for this server; the code is not in the command
- [x] The setup script joins with the code and leaves no code behind
- [x] Two files are copied and proven, and the open page says "2 of 2 checked" by itself
- [x] Nothing on the lent disk is readable, and no file name is on it (7 files searched)
- [x] After one byte of the server's own file was changed, the damaged file is refused, not handed out
- [x] The lent computer gave the file back, and it downloads whole (same SHA-256)
- [x] Through the left menu the administrator sees the computer, its owner and who may lend
- [x] After the removal it erased every copy and its token, and the row left the open page
- [x] Signed out: 401; no page raised an error

Found by the walk and fixed: the pack command ended with an error after a good pack; the local stacks had no folder for repairs;
"Lent computers" was missing in the left menu. The walk above is the repeat on the final version.

## For the operator

Nothing. A computer in another home is needed only for the next step (AZ-4746).
