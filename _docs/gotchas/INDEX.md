# Gotchas

- [Open the acceptance stack by a LAN address only over https; localhost is the plain-http origin](acceptance-lan-address-needs-https.md) — when running the Playwright browser tests, or ACC_HOST in scripts/dev/acceptance-up.sh
- [GitHub runners can carry a newer libpq5 than the pinned PG client: pin the client, not libpq5](ci-runner-libpq5-is-newer-than-the-pg-client.md) — when changing install-tools.sh pg-client-18 or a rust-test job fails installing the PostgreSQL 18 client
- [The checkout has a default ACL (other::---): files in a bind-mounted folder are unreadable for other uids](checkout-default-acl-hides-files-from-other-uids.md) — when a stack container of another uid shares files through e2e-results, or new files show 0660
- [A new workspace crate must join WORKSPACE_PACKAGES in server/tests/crate_graph.rs](new-workspace-crate-must-join-the-planned-package-list.md) — when adding, moving or renaming a crate in src/Cargo.toml members
- [`docker compose start` can answer 0 and leave the container exited; check its start time](compose-start-can-answer-0-without-starting.md) — when e2e-ctl starts a service after a kill, or a harness step runs `compose start`
- [The CI `mobile` job can fail with Maven Central 429 on a cold Gradle cache; that is not the change](mobile-ci-maven-central-429.md) — when the only red CI job is `mobile` with a 429 from Maven Central
- [After a reboot containerd can start before /develop is mounted; images and build snapshots then look gone](containerd-can-start-before-develop-is-mounted.md) — when a build fails with "parent snapshot ... does not exist", the project's images are missing, or the host rebooted
- [Docker on zxstation can run out of network address ranges; the test stack then cannot start](docker-network-address-pools-run-out.md) — when run.sh fails with "all predefined address pools have been fully subnetted"
- [Port 127.0.0.1:9090 on zxstation belongs to another project; the MVP api's ops listener uses 9091](mvp-ops-port-9090-is-taken-on-zxstation.md) — when the MVP api cannot bind or its ops probe answers while the api is down
