# Cargo takes an old `src/target` for current after files came from another checkout

- **Seen:** 2026-12-27 on rig, after a merge: `[build-wasm] FAILED: package lacks export function entry_name_problem`,
  although the function is in the source.
- **What you see:** a build that ends at once and has the code of some days ago.
- **Cause:** Cargo compares file times. `src/target` had been built the day before from a newer copy of files that are
  older on disk here, so nothing looked changed.
- **What to do:** give the sources the time of now, then build again; no content changes:
  `git ls-files 'src/*.rs' 'src/*.sql' 'src/*Cargo.toml' | xargs touch`
