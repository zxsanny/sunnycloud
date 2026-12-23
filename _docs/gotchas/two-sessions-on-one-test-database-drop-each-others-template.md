---
title: Two sessions with different migrations must not share one test database server
applies_when: tests fail with "template database sc_testdb_tpl_... does not exist" while another worktree or session runs tests
source: 2026-12-22, loop 14 beside loop 15
---

`sc_testdb` drops every template that does not match its own migrations. Two trees with different migrations on
`sunnycloud-pg18` therefore delete each other's template and both see random failures. Start a server of your own (the
command is in `ci-parity-tools-are-not-on-the-default-path.md`) and set `DATABASE_URL` to it. Take a host port below
32768: a higher one can be in use for a moment by any outgoing connection, and the container then never starts.
