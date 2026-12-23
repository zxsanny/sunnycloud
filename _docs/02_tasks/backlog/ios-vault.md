---
kind: queue-item
order: 530
source: AZ-4025, AZ-4026, AZ-4027 (flagged concern: no task for the iPhone), batches 238 to 240
origin: agent
severity: high
depends_on: [AZ-4027]
status: blocked
blocked_on: D57 (2026-12-19: what the iPhone does about pictures of the recovery key and vault screens)
created: 2026-12-17
scanned: 2026-12-19
---
# The vault on the iPhone

## Problem
Epic E-28 has no task for the vault. The Rust library (`mobile_vault`) has no Android code and the screens are the shared
Flutter ones, so what is missing is the Swift side.

## Outcome
The iPhone app of v1.2 has the Vault tab with the same screens as Android, the list of vaults included.

## Code sections
`scripts/ci/ios-*.sh` and `mobile-check-bindings.sh` (the library from `mobile_vault` and its Swift), `src/mobile/ios/` (the
vault channel as in `contracts/17_android_app/vault_channel.md`, the Files picker and "Save to Files", lock after 5 minutes
away, no picture of the recovery key), `src/mobile/lib/` only if a screen needs an iOS part.

## Acceptance checks
The vectors of the vault core pass through Swift (they have never run, `NOT-RUN(H-MAC)`). A vault made on Android opens on an
iPhone and the other way round. The app of v1.0 and v1.1 has no vault.

## Needs
The owner's Mac with Xcode.

## Decisions

### D57: the iPhone and pictures of the vault screens (open, asked 2026-12-19)

**Label**: needs attention (a secret on screen: the recovery key). **Situation**: Android sets FLAG_SECURE from `create`
to `recoveryKeyClosed` (`contracts/17_android_app/vault_channel.md:25-26`, `VaultChannel.kt`), so no screenshot,
recording or recent-apps picture shows the key. This item asks for "no picture of the recovery key" on the iPhone, but
iOS has no public way to forbid a screenshot. Nothing in the ACs, restrictions or ADRs settles it; the web vault page
cannot block screenshots either. iOS also saves the app-switcher picture to disk, where it outlives the 5-minute lock.

| | A: Apple's documented measures | B: the "secure text field" layer trick | C: nothing on iOS |
|---|---|---|---|
| What happens | While the vault is open or the key shown: a blank cover in the app switcher (QA1838); hidden while the screen is recorded or mirrored (`UIScreen.isCaptured`); after a screenshot a sheet says the key is now in Photos and should be deleted | A also blanks screenshots, by drawing the screen inside a secure text field's layer | Screenshots, recordings and the app-switcher picture show the key and names |
| Reversible | yes, an app update | yes, an app update | yes |
| If it is wrong | a screenshot the person takes holds the key (as on the web) | the trick stops working after an iOS update (Apple: "no guarantee"; reports of breakage on iOS 18) and the screen may render wrong under Flutter | the app-switcher picture on disk holds the key or names after the lock |
| Standard | public Apple APIs only | undocumented behaviour | — |
| Cost | one small Swift class on the scene delegate, a hook in `create` / `recoveryKeyClosed`; the contract lines made platform-neutral | as A plus the trick, and a device check after every iOS release | 0 |
| Manual steps | none | a check on a real iPhone after each iOS update | none |

**Recommended: A**, decided by "an option that leaks loses" (C leaves the key on disk) and then by standard over own
invention (B relies on behaviour Apple does not promise). **Second opinion** (independent agent, Opus, 2026-12-19):
reached the same option. It also noticed that Android sets FLAG_SECURE only while the key is shown, not on the vault's
file list, which `b_security.md` F32 asks for ("FLAG_SECURE on vault screens"): a separate gap for the Android app.
