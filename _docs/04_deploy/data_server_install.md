# Installing a data server (AZ-4517, ADR-019)

A data server keeps a full copy of the files and of the database for the main server
(E-33); it never serves the site. It runs `sunnycloud data-server run` in its own container, under its own system account and that account's
rootless Docker engine, never on the shared rootful engine (D10). The standby PostgreSQL runs inside the same container
(D26). A main server needs no step for this: everything here happens on the data server's machine.

Script: `deploy/data-server/data-server.sh`. Files it installs: `deploy/data-server/compose.yml`,
`deploy/data-server/sunnycloud-data-server.service`. Image: the `data-server` target of `deploy/docker/api.Dockerfile`
(the release binary on the main database's pinned `postgres:18-trixie` image).

## 1. Root steps first (owner, from D10)

These need root and the owner's word; the script does not do them for you. On zxstation:

1. Say whether the 1.8 TB disk's contents are still needed (N7). Erasing or reformatting it needs the owner's explicit
   word after its contents are seen. The script never touches what is on the disk: it refuses a folder that is not
   empty.
2. Prepare and mount the file disk, with storage mounted before anything that writes to it starts (gotcha
   `containerd-can-start-before-develop-is-mounted`). Create one empty folder on it for the copies.
3. Install what a per-user rootless engine needs: `uidmap` (newuidmap, newgidmap), `rootlesskit`, `slirp4netns`, and
   Docker's `dockerd-rootless-setuptool.sh` (Debian/Ubuntu: `docker-ce-rootless-extras`). They are not installed today
   (trial host facts).
4. Create a separate administrator account that agents never use.
5. Remove every working account from the `docker` and `lxd` groups; remove sudo from the working account.
6. Move development to per-user rootless Docker, and the other projects' containers off the shared engine; protect the
   shared engine's data folders.
7. Move rig deploy access (the login and rig's secret files now held by the working account) to the administrator
   account.
8. End every session started before these changes (log out or reboot): an old session keeps the old rights.

Risk: the project's test stacks and other projects may not run under a per-user engine. Try them right after these
steps and report what fails before installing the data server.

## 2. Install

On the admin page of the main server, Data servers tab: add a data server and keep its join code on screen.

As the administrator, from a checkout of the release the main server runs (its commit and its `SUNNYCLOUD_VERSION`):

```bash
sudo deploy/data-server/data-server.sh install <commit> <version>
```

The script:

- creates the system account `sunnycloud-data` (home `/var/lib/sunnycloud-data`, 0700, no login shell, no groups) and
  refuses one that is in `docker`, `lxd`, `sudo`, `wheel` or `adm`; gives it subordinate uids, lingering and its own
  rootless engine;
- asks the folder for the copies and the space they may use (R3), the main server's web address, and an optional
  private address to use instead (D8); it refuses a folder that is missing, not empty, not writable, not on a mounted
  disk of its own, or on the disk that holds the keys (the account's home);
- asks the join code without showing it and leaves it for the first start in the account's folder, readable by the
  data server only; the release removes it once used (D9);
- builds the image of that commit with the account's own engine (the first build compiles Rust for a while);
- installs the systemd user unit, which starts the data server at boot with nobody logged in, and only while the file
  disk is mounted;
- waits for the join, then runs the completeness check.

The key pair, the token, the master keys and the secrets arrive sealed and stay in `/var/lib/sunnycloud-data/root`
(0700, owned by the container's user), on the system disk, not on the file disk. Nobody copies a key, secret or token by
hand, and none passes through git, chat or a log.

## 3. Day to day

| What | How |
|------|-----|
| Is anything missing for a takeover? | `sudo deploy/data-server/data-server.sh check` (`sunnycloud data-server check`: key, key check, replication secrets, token, newest master key, release) |
| Follow its log | `sudo journalctl --user -M sunnycloud-data@ -u sunnycloud-data-server -f` |
| The main server moved to a new release | `sudo deploy/data-server/data-server.sh update <commit> <version>` |
| Revoked, or the main database was restored from an older copy | Add it again on the admin page and run `install` again with the new code: the folder, space and addresses are kept |
| Remove | `sudo deploy/data-server/data-server.sh uninstall`: the unit and the container go; the account, its folder and the copies stay until the owner says to delete them. Revoke it on the admin page too. |
| Check-in (D14) | Put the address in a file readable by the container's user and add `SUNNYCLOUD_CHECK_IN_URL_FILE=<path in the container>` to `/var/lib/sunnycloud-data/data-server.env` |

The unit restarts the data server after a crash, every minute. It does not restart after exit 2 (revoked, not
enrolled, a refused join): the setup has to run again with a new code.

## 4. Manual checks (recorded once, after the root steps)

| AC | Check |
|----|-------|
| AC-1 | Install with answers, then the four refusals: a missing folder, a read-only disk, a folder on the system disk, a folder on the keys' disk |
| AC-2 | From each non-administrator account: read the key, the token, a secret and a database file; connect to the database; use a container engine; `sudo`; `id` shows no `docker` or `lxd` group. All refused |
| AC-3 | After the first join: owners and modes of the root folder, the join code gone, `check` passes, no code, token or key in a log or in git |
| AC-4 | Reboot with nobody logged in: it runs. Reboot with the disk unmounted: the unit does not start, the journal says the mount point is missing, nothing is written |
| AC-5 | Remove one item (for example the replication slot file): `check` names it and exits 1 |
| AC-6 | With a private address: connections go there (`ss -tnp` in the container's namespace); without: to the web address |
