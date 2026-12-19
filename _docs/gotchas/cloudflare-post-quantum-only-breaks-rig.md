---
title: Cloudflare's "Post-quantum hybrid" compliance option makes drive.zxsanny.com answer 525, because rig's nginx has OpenSSL 3.0
applies_when: drive.zxsanny.com answers 525 while `rig-deploy.sh status` probes are 200, or the Cloudflare SSL/TLS origin settings change
source: 2026-12-19, deploy of a6658e92
---

With SSL/TLS → "Origin connection & post-quantum encryption" → Compliance requirements → "Post-quantum hybrid" ticked,
Cloudflare offers the origin only post-quantum key exchanges. rig runs Ubuntu 24.04 with OpenSSL 3.0.13, which has no
ML-KEM, so every handshake fails (alert 40) and every page is 525; nginx logs nothing from Cloudflare. Check through a
tunnel with an OpenSSL 3.5 client: `ssh -N -L 18443:127.0.0.1:443 rig` and
`openssl s_client -connect 127.0.0.1:18443 -servername drive.zxsanny.com -groups X25519MLKEM768 -tls1_3` (refused) versus
`-groups X25519` (works). Keep the option off and "Automatic key exchange" on until rig's nginx links OpenSSL 3.5 or newer
(Ubuntu 26.04, or an nginx built against it): Cloudflare then picks the post-quantum exchange by itself.

Resolved 2026-12-19: rig was upgraded to Ubuntu 26.04.1 (OpenSSL 3.5.5, nginx linked to it); the tunnel check with
`-groups X25519MLKEM768` now connects. If 525 comes back after a host change, run the same check first.
