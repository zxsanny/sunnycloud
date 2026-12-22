# Lending disk space of a Linux computer (AZ-4743, ADR-023)

A family member's computer that stays on can keep encrypted copies of the files on the Sunnycloud server. It cannot read
them: no key, name or account data ever reaches it.

At first these are second copies. When the server's own disk runs full, large files older than 30 days leave it and lie
only on lent computers, always on two, of two different people. That is how lending adds space for everybody. It counts
once computers of two people have been on for a day, nine hours out of ten.

## 1. On the computer that lends

Needed: Linux on a 64-bit Intel or AMD processor, Docker with the compose plugin, and an account that may use Docker (not root).

1. On the Account page of the web app, under "Storage you lend", give the computer a name and press "Add computer".
2. Copy the command shown there, paste it into a terminal on that computer, and answer two questions: which folder, and how
   many GiB at most. The command works once, for 15 minutes.

It downloads the program from the site, joins and starts. From then on it starts by itself with the computer. 20 GiB of the disk
always stay free for its owner.

The commands below are in the lent folder, for example `~/sunnycloud-lent/setup/storage-machine.sh status ~/sunnycloud-lent`.

| Command | What it does |
|---|---|
| `storage-machine.sh status DIR` | whether it runs, and its last messages |
| `storage-machine.sh limit DIR 800GiB` | another limit. With a lower one, copies that no longer fit are erased at the server's order; files the server has nowhere else go only after it has them back |
| `storage-machine.sh update DIR` | run from a newer unpacked setup file (section 2): runs that version |
| `storage-machine.sh stop DIR` | stops it; the copies stay |

## 2. By hand, and newer versions

The setup file is at `https://drive.zxsanny.com/lend/sunnycloud-storage-machine.tar.gz`; it holds no secret. Every deploy packs it
from the running version (`rig-deploy.sh`, into `shared/lend/`). On another install, whoever runs the server puts `lend.sh` and the
packed file into the `lend` folder beside `compose.yml`:

```bash
deploy/storage-machine/storage-machine.sh pack <image of the running release> sunnycloud-storage-machine.tar.gz
```

Unpacked, it joins without the one command and then asks for the code (the part between the quotes of the command on the page):

```bash
./storage-machine.sh join --folder /mnt/big-disk/sunnycloud --limit 500GiB --keep-free 50GiB --server https://drive.zxsanny.com
```

The program is the server's own image, run as `sunnycloud storage-machine run`.

## 3. Stop lending

Remove the computer on the Account page and leave it on. It first sends back the files that the server has nowhere else;
the page says how many are left ("Leaving"). Then it is asked to erase its copies, and `status` says "removed". Only after
that run `stop` and delete the folder.

Never delete the folder first: a file whose two computers are both gone is lost.

## What switching it off means

- For an hour or a night: nothing is lost. Files that lie only on lent computers open from the other computer; when both are
  off, the web app says so and they open again as soon as one is on.
- For a week: the server fetches its files from the other computer and gives them another second copy.
- A backup of the server does not hold the files that left it. They are safe as long as one of their two computers is.

## What it does in trouble

- The server cannot be reached, or refuses it: it keeps its copies and tries again every minute.
- "no room for a file": the limit or the free space is reached. Raise the limit or free space.
- The disk is not mounted: it does not start, or finds no token and waits. It never fills the disk underneath.
- The server's database was restored from an older copy: get a new join code and run `join` again with the same folder.
  Copies already there are used again.
