# Decisions — loop 46

## D1 — Three more decoders and a de-interlacing filter for camcorder clips
**Status**: accepted by the owner, 2026-12-27 (a wider decoder list was the owner's decision before: S5-D1).
**Today**: ffmpeg in the decoder container may use a fixed list of formats and codecs. `mpegts` is on it, the sound of camcorders is not, so a clip fails.
**Choice**: add `pcm_bluray`, `ac3` and `pgssub` (nothing else), and run `bwdif` before the downscale.
- Reversible: yes, take the three names out again.
- If it is wrong: a bug in one of the decoders runs inside the container that has no network, no secrets and no write access.
- Standard: yes, ffmpeg's own decoders. Automation: complete.
- `pgssub` shows nothing; without it ffprobe refuses every clip that has a subtitle track.
**`params_version` stays 1**: a higher number would hide every thumbnail and MP4 until it was made again.
**Second opinion**: agrees.

## D2 — Clips stored before this change
**Status**: accepted by the owner, 2026-12-27: by file name.
**Choice**: one migration gives files named `.mts` or `.m2ts` their type and queues their jobs for one hour after the last report of a worker (the clock of the application, never `now()`), at low priority.
**Second opinion**: differs. It would add a small background task that reads the first bytes of each stored file. That also finds clips with another name, but it is code that runs once and stays.
**Why the migration**: the type is never served inline, and the decoder checks the bytes itself, so a wrong name costs one failed job.
- Reversible: yes (the down migration). If it is wrong: nothing.

## D3 — How zip files are read and protected
**Status**: accepted by the owner, 2026-12-27.
**Choice**: in the browser with `@zip.js/zip.js` 2.29.0 (BSD-3-Clause, no dependencies). A password makes a WinZip AES-256 zip. AES and the old ZipCrypto can be read; ZipCrypto is never written, because it can be broken with a few known bytes.
- Reversible: yes for the library; a zip once made keeps its format, which 7-Zip opens (checked with 7-Zip 26); WinZip made the format.
- If it is wrong: leak of what is in a protected zip.
- Limits the person is told: file names stay visible, Windows' own zip window cannot open it, a forgotten password cannot be recovered.
- The password stays in the browser's memory: never stored, logged or sent.
**Second opinion**: agrees.
**Simplest alternative**: `fflate`, which the app has already. It has no encryption at all.
