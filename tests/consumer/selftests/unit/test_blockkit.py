"""Unit tests of blockkit: the file hash against the shared known-answer vectors, the calls of a block upload, and the
dense-file generator. No stack needed: the drive is a recording fake."""
import io
import json

import pytest

import blockkit

# src/shared/ids_hashing/tests/vectors/hashing.txt (`file` lines): the bytes are `i % 251`.
VECTORS = {
    0: "e8ed45c34e7d98f0507f8ba85084391d7f17bb8af7fde2299816a6e28db5991c",
    2 * 1024 * 1024: "51070c1b49ac80cfb32ee0ee308a082eebefc7e4c2fb3aeb42a7d3e24573dd5a",
    2 * 1024 * 1024 + 1: "5520a63b594dc404b23b16e8067eb38eb17fe84d938325af8c68e791235850ae",
}


def vector_bytes(length):
    return bytes(i % 251 for i in range(length))


class RecordingDrive:
    def __init__(self, need_blocks):
        self.calls = []
        self.need_blocks = need_blocks

    def ok(self, expected, path, method="GET", body=None, headers=None):
        self.calls.append((expected, path, method, body, headers))
        if path == "/api/v1/uploads":
            return {"outcome": "session", "upload_id": "u-1", "need_blocks": self.need_blocks,
                    "block_size": blockkit.BLOCK_SIZE}
        if path == "/api/v1/commits":
            return {"outcome": "published", "node_id": "n-1", "revision_id": "r-1"}
        return None


@pytest.mark.parametrize("length", sorted(VECTORS))
def test_the_file_hash_of_the_block_hashes_matches_the_known_answer(length):
    # Arrange
    hashes = [blockkit.blake3(block).digest() for block in blockkit.blocks(io.BytesIO(vector_bytes(length)))]

    # Act
    digest = blockkit.file_hash(hashes)

    # Assert
    assert digest == VECTORS[length]


def test_an_upload_starts_a_session_sends_each_needed_block_with_its_hash_and_commits_the_block_list():
    # Arrange
    data = vector_bytes(2 * blockkit.BLOCK_SIZE + 1)
    drive = RecordingDrive(need_blocks=[0, 2])

    # Act
    result = blockkit.upload(drive, "p-1", "big.bin", io.BytesIO(data))

    # Assert
    start, put_0, put_2, commit = drive.calls
    assert start[1:4] == ("/api/v1/uploads", "POST", start[3]) and start[3]["declared_size"] == len(data)
    assert {k: start[3][k] for k in ("parent_id", "name")} == {"parent_id": "p-1", "name": "big.bin"}
    assert (put_0[0], put_0[1], put_0[3]) == (204, "/api/v1/uploads/u-1/blocks/0", data[:blockkit.BLOCK_SIZE])
    assert put_2[1] == "/api/v1/uploads/u-1/blocks/2" and put_2[3] == data[-1:]
    assert put_2[4] == {"X-Blake3": blockkit.blake3(data[-1:]).hexdigest()}
    assert commit[1] == "/api/v1/commits" and len(commit[3]["blocklist"]) == 3
    assert result == {"node_id": "n-1", "revision_id": "r-1", "file_hash": blockkit.file_hash(
        [bytes.fromhex(h) for h in commit[3]["blocklist"]])}


def test_a_dense_file_starts_with_its_head_is_seeded_and_its_manifest_hash_is_its_file_hash(tmp_path):
    # Arrange
    size = blockkit.BLOCK_SIZE + 100

    # Act
    first = blockkit.dense_file(tmp_path / "a.bin", size, "seed-1", b"HEAD")
    other_seed = blockkit.dense_file(tmp_path / "b.bin", size, "seed-2", b"HEAD")

    # Assert
    data = (tmp_path / "a.bin").read_bytes()
    hashes = [blockkit.blake3(block).digest() for block in blockkit.blocks(io.BytesIO(data))]
    assert (len(data), data[:4]) == (size, b"HEAD")
    assert first["file_hash"] == blockkit.file_hash(hashes)
    assert other_seed["file_hash"] != first["file_hash"]
    assert json.loads((tmp_path / "a.bin.manifest.json").read_text())["file_hash"] == first["file_hash"]


def test_a_dense_file_whose_manifest_matches_is_kept_and_a_changed_one_is_written_again(tmp_path):
    # Arrange
    path = tmp_path / "a.bin"
    blockkit.dense_file(path, 1000, "seed-1")
    path.write_bytes(b"\x00" * 1000)  # same size: only the manifest says what it should hold

    # Act
    kept = blockkit.dense_file(path, 1000, "seed-1")
    kept_bytes = path.read_bytes()
    rewritten = blockkit.dense_file(path, 1000, "seed-2")

    # Assert
    assert kept_bytes == b"\x00" * 1000
    assert rewritten["seed"] == "seed-2" and path.read_bytes() != kept_bytes
    assert kept["seed"] == "seed-1"
