# Rust already links with lld here

**Fact.** On `x86_64-unknown-linux-gnu`, the pinned Rust 1.100.1 links with its own bundled lld, on the developer machine and in the
`rust:1.100.1-trixie` image (which has no `ld.lld` on its path). Setting `-C link-arg=-fuse-ld=lld` changes nothing and forces a full rebuild.

**Also.** An empty `CARGO_TARGET_<TRIPLE>_RUSTFLAGS=` does not clear `rustflags` of `.cargo/config.toml`: cargo still passes them.

**Check.** `readelf -p .comment <binary>` shows `Linker: LLD ...`; `cargo build -v` shows the flags. Found at the merge check of loop 20, 2026-12-22.
