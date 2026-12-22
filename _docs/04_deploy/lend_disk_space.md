# Lending disk space of a Linux computer (AZ-4743, ADR-023)

A family member's computer that stays on can keep encrypted copies of the files on the Sunnycloud server. It cannot read
them: no key, name or account data ever reaches it.

At first these are second copies. When the server's own disk runs full, large files older than 30 days leave it and lie
only on lent computers, always on two, of two different people. That is how lending adds space for everybody. It counts
once computers of two people have been on for a day, nine hours out of ten.

Files: `deploy/storage-machine/storage-machine.sh` and `compose.yml`. The program is the server's own image, run as
`sunnycloud storage-machine run`.

## 1. Make the file to hand over (whoever runs the server)

```bash
deploy/storage-machine/storage-machine.sh pack <image of the running release> sunnycloud-storage-machine.tar.gz
```

Give the file to the family member. It holds no secret.

## 2. On the member's computer

Needed: Linux, Docker with the compose plugin, an account that may use Docker, and a new empty folder on the disk to lend.

1. On the Account page of the web app, under "Storage you lend", add the computer. Keep the join code on screen: it works
   once, for 15 minutes.
2. Unpack the file, then in its folder:

```bash
./storage-machine.sh join --folder /mnt/big-disk/sunnycloud --limit 500GiB
```

It asks for the code and starts. From then on it starts by itself with the computer.

| Command | What it does |
|---|---|
| `storage-machine.sh status DIR` | whether it runs, and its last messages |
| `storage-machine.sh limit DIR 800GiB` | another limit. With a lower one, copies that no longer fit are erased at the server's order; files the server has nowhere else go only after it has them back |
| `storage-machine.sh update DIR` | after unpacking a newer file, runs that version |
| `storage-machine.sh stop DIR` | stops it; the copies stay |

`--keep-free 50GiB` with `join` sets what stays free on the disk for its owner (20GiB when not given).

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
