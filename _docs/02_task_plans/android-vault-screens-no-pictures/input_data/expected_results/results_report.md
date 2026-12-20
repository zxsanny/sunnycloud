# Expected results: Android vault screens make no picture (loop 11)

| input | expected |
|---|---|
| `screenShown {shown: true}` | window secure |
| `screenShown {shown: false}`, no recovery key shown | window not secure |
| `create` answered (recovery key), then `screenShown {shown: false}` | window secure until `recoveryKeyClosed` |
| VaultScreen built, then the tab changes | channel gets `screenShown(true)`, then `screenShown(false)` |
