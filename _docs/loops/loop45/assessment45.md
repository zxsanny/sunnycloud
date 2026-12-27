# Feature assessment — loop 45

loop: 45
feature: post-quantum-key-exchange
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | Our app talks to the live site | covered | the real client: X25519MLKEM768 |
| 2 | A self-hosted server without the new exchange | covered | `tls.rs` test: X25519 |
| 3 | Cloudflare to rig | covered | `openssl s_client` against rig's nginx |
| 4 | The server's own outbound calls, the data server's tunnel | covered | the same provider; the crates' tests pass |
| 5 | An old network box that drops a larger first message | out-of-scope | not tried; browsers send the same size since 2024 |
| 6 | iPhone, macOS and Windows builds | open | N32 in the operator list |
