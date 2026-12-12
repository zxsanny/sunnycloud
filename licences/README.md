# Third-party notices

Owner decision D36 (2026-12-12): every app build carries its complete third-party notices, generated at build time.

- `about.toml`, `about.hbs`: cargo-about's configuration and plain-text template for the Rust crates an app links.
  `accepted` lists every licence `src/deny.toml` allows; cargo-deny stays the gate.
- `extra/*.txt`: what no package manager knows (a data file, a font, the Android libraries). Header `title:`,
  `apps:` (web mobile desktop), optional `file:` (a repository path holding the text), then `---` and the text.
- `scripts/licences/notices.sh APP OUT -- <cargo-about args>` renders the Rust entries of one crate graph followed by
  the `extra/` entries of APP; `scripts/licences/check-notices.sh APP FILE` fails when a built notices file lacks one
  of them.

Web (AZ-4620): the build adds the npm packages it ships. Phone app (AZ-4621): Flutter adds the Dart packages itself.
A new embedded data file or font needs an entry here: nothing detects it.
