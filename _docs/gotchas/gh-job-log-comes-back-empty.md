---
title: `gh run view --log` can print nothing and exit 0; read a job's log through the API
applies_when: reading a CI job log on zxstation (gh 2.46.0)
source: 2026-12-13, decoder-suite failure on d1ec230
---

`gh run view <run> --log-failed` and `gh run view --job <job> --log` wrote zero bytes with exit code 0 for a finished run. The empty file looks like a job that printed nothing. This returns the log:

```bash
gh api repos/{owner}/{repo}/actions/jobs/<job-id>/logs > job.log
```

The job ids are in the output of `gh run view <run>`.
