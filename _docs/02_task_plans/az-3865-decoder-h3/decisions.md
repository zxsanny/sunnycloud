# AZ-3865 decisions

## D10: a PNG whose metadata chunk is a decompression bomb (G-10-8)

**Needs attention because**: it changes the expected result of an acceptance check (IT-10-20) or the decoder's behaviour on hostile input, a security topic.
**Came up in**: implement batch 142, AZ-3865 worker, Discovered row 1 (IT-10-20 corpus).
**Decision**: IT-10-20 lists "zip-bomb metadata" among the red-team items that must end in a typed `DecodeError` (`git show HEAD:_docs/02_document/components/10_decoder/tests.md`, lines 177-178; `components/10_decoder/description.md:113` "zip bomb inside metadata"). On the production container a valid 64x64 PNG whose `zTXt` chunk inflates to 1 GiB renders: `ImageResult` 64x64, a WebP with only a `VP8 ` chunk, memory 7 MiB, 1 s, no restart. AZ-3865 AC-6 is keyed to the DS-16 items, and DS-16 (`_docs/02_document/tests/test-data.md:34`) and AC-25 (`_docs/00_problem/acceptance_criteria.md:88`) do not list this item, so AZ-3865 itself passes; the conflict is between the code and the IT-10-20 text.

**Evidence**
- Measured (batch 142, `src/decoder/tests/container/it_metadata_bombs.rs`, release image, production flags, both decoders, cgroup `memory.peak`): every variant ended in a typed answer, none in an OOM-killed runner or a lost connection.

| Variant | Outcome | Peak memory |
|---|---|---|
| 1 zTXt, 1 GiB of zeros | `ImageResult`, 1 s | 7 MiB |
| 1,000 zTXt x 4 MiB of letters (about 100 read) | `ImageResult`, 18 s | 1,800 MiB on the 2 GiB interactive container |
| 99 zTXt x 50 MiB of letters (4.8 GiB) | `LimitExceeded{memory}`, restart | 2,048 MiB (interactive: kernel OOM kill of the `vips` child, mapped typed) |
| 99 zTXt x 50 MiB of zeros | probe 102 s; render `LimitExceeded{wall}` after 218 s (fixed in batch 142: the wall now bounds the job) | 214 MiB |
| 1 compressed iTXt, 1 GiB | `ImageResult`, 1 s | 7 MiB |
| iCCP claiming 1 GiB | `ImageResult`, 65 ms | 6 MiB |
| iCCP of 50 MiB, no tags | `ImageResult`, 1.5 s | 304 MiB |

- The limits behind it, read in the image's build stage: libvips 8.18.7 `vipspng.c:342` `png_set_chunk_malloc_max(50 MiB)`, `:350` `png_set_chunk_cache_max(100)`, at most 50 text chunks copied into metadata (`pforeign.h:40`); libpng 1.6.48 (Debian package, pinned by the base image digest only). The thumbnail strips metadata (`src/decoder/src/image.rs:125` `keep=none`; asserted `it_media_image.rs:191-196`).
- libheif 1.23.7 is built with `WITH_HEADER_COMPRESSION=OFF` and without zlib: deflate-encoded XMP items are refused unread (`Unsupported_header_compression_method`), so the HEIF variant cannot be built.
- Consumers: `src/decoder/tests/container/it_corpus.rs:319-349` (the `known_failure_` case until batch 145; since then the six gated cases of `it_metadata_bombs.rs`), `scripts/ci/decoder-suite.sh` (gate leaves out `known_failure_*` and `measure_*`), `tests.md` IT-10-20 and G-10-8, `test-data.md` DS-16, `description.md:113`.

**Not verified**: the libpng limits of a future base image (the version is not pinned by name); JPEG, WebP and GIF metadata are raw (no amplification) by format reading, not by a measured case.

| | A: accept the bounded render | B: refuse an oversized metadata chunk |
|---|---|---|
| What changes | IT-10-20's expected result for metadata bombs becomes: a typed answer, a render without metadata or `LimitExceeded`, memory within the container, no exposure; the metadata bombs get their own recipe next to DS-16; the `known_failure_` case becomes a gating case asserting exactly that; the decoder is unchanged | the runner parses PNG (and HEIF) chunks before libvips and answers `Corrupt` or `LimitExceeded` above a size |
| Reversible | yes (docs and tests) | yes (runner change and image rebuild) |
| If it is wrong | a hostile 4 MB file can still use up to about 1.8 GiB for 18 s on the interactive decoder; the memory limit and the restart contain it | a new parser in front of libvips is new attack surface; a bound on compressed size does not bound the inflated size, so it must inflate itself |
| Standard | libpng's and libvips' own chunk limits, the container memory limit | own invention (Pillow refuses large text chunks by default) |
| Cost | none for normal photos | a chunk walk per photo; real files with large metadata could be refused |
| Automation | by itself once the docs and the case change | by itself once built |

**Simplest alternative**: flip the assert of the `known_failure_` case to accept `ImageResult`; it lost because it would accept success without checking memory.

**Recommendation**: A, decided by the simpler option: the bomb is already defused by libpng and libvips limits with bounded memory and typed ends, and B adds parsing surface for no safety gain.
**Second opinion**: agrees (A, with the memory assertions and the multi-chunk, iTXt and iCCP variants measured first, which batch 142 did).
**Outcome**: decided 2026-11-29 by the operator: A, the bounded render is accepted (OPERATOR_TODO D10). Applied in batch 145: the IT-10-20 metadata-bomb case gates with the new expected result; the decoder is unchanged.

Side findings of the measurement (not part of D10): the interactive container's memory (2 GiB) equals `photo_memory` (2 GiB), so the kernel OOM killer acts before the runner's guard; the answer stays typed because the kernel picks the `vips` child (Discovered row in batch 142).
