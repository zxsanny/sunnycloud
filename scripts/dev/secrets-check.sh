#!/usr/bin/env bash
# Checks the encrypted store without any key (AZ-4403): every manifest name has its <name>.sops, every .sops file is
# in the manifest, each one is SOPS-encrypted (no plain value) for exactly the recipients of .sops.yaml.
# usage: scripts/dev/secrets-check.sh        exit 0 when everything holds, 1 otherwise
set -euo pipefail
# shellcheck source=scripts/dev/secrets-lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/secrets-lib.sh"

cd "$REPO_ROOT"
python3 -I - "$VAULT_DIR" "$REPO_ROOT/.sops.yaml" <<'PY'
import json, pathlib, re, sys
vault, rules = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]).read_text()
expected = set(re.findall(r"age1[0-9a-z]{58}", rules))
names = [l.split()[0] for l in (vault / "MANIFEST").read_text().splitlines() if l.strip() and not l.lstrip().startswith("#")]
stored = {p.name[: -len(".sops")] for p in vault.glob("*.sops")}
problems = []
problems += [f"{n}: in the manifest, no {n}.sops" for n in names if n not in stored]
problems += [f"{n}.sops: not in the manifest" for n in sorted(stored - set(names))]
for n in sorted(stored & set(names)):
    doc = json.loads((vault / f"{n}.sops").read_text())
    data, meta = doc.get("data", ""), doc.get("sops", {})
    if not (isinstance(data, str) and data.startswith("ENC[AES256_GCM,")):
        problems.append(f"{n}.sops: the value is not SOPS-encrypted")
    got = {r.get("recipient") for r in meta.get("age", [])}
    if got != expected:
        problems.append(f"{n}.sops: recipients differ from .sops.yaml ({len(got)} vs {len(expected)})")
    if not meta.get("mac"):
        problems.append(f"{n}.sops: no MAC")
for p in problems:
    print(f"[secrets-check] FAILED: {p}")
print(f"[secrets-check] {len(names)} names, {len(stored)} stored, {len(problems)} problem(s)")
sys.exit(1 if problems else 0)
PY
