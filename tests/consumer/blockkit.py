"""Files of any size on the stack: the block upload of the uploads routes (`POST /api/v1/uploads`, `PUT
.../blocks/{index}`, `POST /api/v1/commits`), the file hash the server computes, and DS-25 (test-data.md: one GiB,
dense, seeded) with its manifest.

A block is 2 MiB (the protocol constant, `sc_ids::BLOCK_SIZE`), its hash BLAKE3 of its bytes; the file hash is BLAKE3
`derive_key` with the context `sunnycloud file v1` over the ordered block hashes (`sc_ids::rollup`). Both stream: one
block is in memory at a time."""
import json
import os
import uuid
from pathlib import Path

from blake3 import blake3

BLOCK_SIZE = 2 * 1024 * 1024
FILE_CONTEXT = "sunnycloud file v1"
DS25_SIZE = 1024 ** 3
DS25_SEED = "ds-25 big-file-1g v1"
# An MP4 head (`ftyp` with the `isom` brand, then a `free` box): the API types a file from its head only (03 sniff.rs,
# AC-47), so this is what makes DS-25 a video input. The rest of the file is seeded bytes.
MP4_HEAD = b"\x00\x00\x00\x20ftypisom\x00\x00\x02\x00isomiso2avc1mp41" + b"\x00\x00\x00\x08free"


def blocks(source):
    """The blocks of a binary file object from where it stands, each at most `BLOCK_SIZE` bytes."""
    while True:
        block = source.read(BLOCK_SIZE)
        if not block:
            return
        yield block


def file_hash(block_hashes):
    """The file hash, in hex, of the ordered block hashes (32 bytes each); no block is the zero-length file."""
    hasher = blake3(derive_key_context=FILE_CONTEXT)
    for block_hash in block_hashes:
        hasher.update(block_hash)
    return hasher.hexdigest()


def upload(drive, parent_id, name, source):
    """Uploads the binary file object `source` (read from its start) as `name` in `parent_id` through an upload
    session: every block the server asks for, each with its BLAKE3, then the commit of the block list. Returns
    `{"node_id", "revision_id", "file_hash"}`."""
    size = source.seek(0, os.SEEK_END)
    source.seek(0)
    started = drive.ok(200, "/api/v1/uploads", "POST", {"parent_id": parent_id, "name": name, "declared_size": size,
                                                        "client_key": str(uuid.uuid4())})
    assert started["outcome"] == "session" and started["block_size"] == BLOCK_SIZE, started
    upload_id, needed = started["upload_id"], set(started["need_blocks"])
    hashes = []
    for index, block in enumerate(blocks(source)):
        digest = blake3(block).digest()
        hashes.append(digest)
        if index in needed:
            drive.ok(204, f"/api/v1/uploads/{upload_id}/blocks/{index}", "PUT", block, {"X-Blake3": digest.hex()})
    committed = drive.ok(200, "/api/v1/commits", "POST", {"upload_id": upload_id, "parent_id": parent_id, "name": name,
                                                          "blocklist": [h.hex() for h in hashes]})
    assert committed["outcome"] == "published", committed
    return {"node_id": committed["node_id"], "revision_id": committed["revision_id"], "file_hash": file_hash(hashes)}


def dense_file(path, size, seed, head=b""):
    """Writes `size` bytes to `path`: `head`, then the BLAKE3 output stream keyed by `seed` (every byte written, no
    hole). Returns the manifest `{"size", "seed", "head", "file_hash"}`, also written next to the file as
    `<name>.manifest.json`; a file whose manifest already says the same is kept as it is."""
    path = Path(path)
    manifest_path = path.with_name(path.name + ".manifest.json")
    if manifest_path.exists() and path.exists() and path.stat().st_size == size:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        if (manifest["size"], manifest["seed"], manifest["head"]) == (size, seed, head.hex()):
            return manifest
    stream = blake3(derive_key_context=f"sunnycloud e2e dense {seed}")
    hashes = []
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("wb") as out:
        for start in range(0, size, BLOCK_SIZE):
            length = min(BLOCK_SIZE, size - start)
            block = (head + stream.digest(length - len(head), seek=0))[:length] if start == 0 \
                else stream.digest(length, seek=start - len(head))
            out.write(block)
            hashes.append(blake3(block).digest())
    manifest = {"size": size, "seed": seed, "head": head.hex(), "file_hash": file_hash(hashes)}
    manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
    return manifest


def ds25(directory):
    """DS-25 as a video input: `(path, manifest)`, made once per results folder."""
    path = Path(directory) / "ds-25-big-file-1g.mp4"
    return path, dense_file(path, DS25_SIZE, DS25_SEED, MP4_HEAD)
