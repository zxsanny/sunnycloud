# Design decisions: vault format version 1

The stored bytes of the vault (AZ-4009, AZ-4010, AZ-4011) had open points that the contract forbids building on
(`vault_format.md`, "Until a point is frozen no implementation task treats it as decided"). The owner's order of
2026-11-12 (19 `description.md` section 11): freeze, implement, then the external review, then v1.2. No vault exists yet.

## Asked

### D49: what seals the vault header

**Needs attention because**: it is cryptography, and every vault ever made carries these bytes.
**Came up in**: reading AZ-4009 and AZ-4010 before building them (batch 229, Discovered row 1)
**Decision**: the header keeps the vault key twice, locked with the passphrase and locked with the recovery key. As
written, both locks also seal every other header field. That cannot be built:

1. A new passphrase changes the salt and the counter, so the recovery copy would stop opening. The recovery key is shown
   once and kept nowhere, so the copy cannot be sealed again. AZ-4010 AC-5 wants it to open every later header.
2. Each lock ignores the other one's bytes, so `unlock` would not notice a changed recovery copy, against AC-61 and
   AZ-4010 AC-1.
3. The header must hold the server's vault id, but the server makes that id after it has received the header.

**Evidence**: `vault_format.md` (header table, open points 1, 3, 7); `vault_core_api.md` (`rewrap_header`,
`unlock_with_recovery`); ADR-007 "Construction"; 19 `description.md` section 3; AZ-4010 AC-1, AC-5;
`acceptance_criteria.md:48`; `vault_http_api.md:20`; `src/components/20_vault_service/src/service.rs` `create_vault`
(`id: new_id(...)` after the header arrived); 20 `tests.md` IT-20-3 (an old header must answer `HeaderRolledBack`);
20 `description.md:56` (limit 1024 bytes)
**Not verified**: AZ-4013, AZ-4014, AZ-4017 in full; the 17 and 18 vault text

| | A: one seal over the whole header, made with the vault's own key | B: keep both locks over the whole header |
|---|---|---|
| Reversible | yes until v1.2 ships; afterwards a new format version and updated clients, no file is encrypted again | the same |
| If it is wrong | forged data: the server could change the name, the counter or a lock unnoticed; the external review checks it | data loss: a missed step leaves a vault whose recovery key no longer works |
| Standard | yes: the `age` file format seals its header the same way; the exact layout is ours | the AEAD's own associated data, but used where it does not fit |
| Critical resource | none named; 32 bytes and one check | none named |
| Automation | by itself | manual: the person types the recovery key at every passphrase change, or writes down a new one |

**A in detail** (557 bytes, big-endian, fixed length): `format_version` 1, `generation` 8, `vault_id` 16 (random, made by
the client), `m_cost` `t_cost` `p_cost` 4 each, `salt` 16, passphrase lock 72, recovery lock 72, encrypted name 296
(nonce 24, padded name 256, tag 16), key commitment 32, seal 32. Both locks bind only a context string and `vault_id`. The
seal is keyed BLAKE3 over all bytes before it; its key, the name key and the recovery locking key come from BLAKE3
`derive_key`, one context each. No chunk size in this header: it stays in each file's header. A name change needs no
passphrase. `unlock` compares the counter with the pin before Argon2. `rewrap_header` and the rename take the current
header bytes; `unlock_with_recovery` also takes the pin.

**Simplest alternative**: no seal; the recovery lock binds only the vault id, the passphrase lock everything else. It lost
because opening with the recovery key would accept a changed name, counter or passphrase lock.

**What goes wrong → what happens**

| who or what is wrong, and in which direction | A | B |
|-----------------------------------------------|---|---|
| The server changes any byte | refused | a change in the other lock is not noticed |
| The server mixes parts of an old and a new header | refused | partly noticed |
| The server sends an older header | refused on a device that saw a newer one; a new device accepts it (stated limit) | the same |
| The passphrase is changed and the recovery key is not at hand | works, the recovery key stays valid | not possible |
| Someone has an old header and the old passphrase | can read the vault; a new passphrase does not help (stated limit) | the same |
| Two devices change the header at once | one wins, the other gets 412, reads again and retries | the same |

**Recommendation**: A, decided by being the only one where the recovery key survives a new passphrase without a manual step
**Second opinion**: one keyed seal under the vault key over the whole header, the locks bound to the vault id only:
agrees. It added the late server id, the pin check before Argon2, and passing the current header into a change.
**Outcome**: A, owner, 2026-12-15
**Flagged**: ADR-007 and AZ-4009, tagged `revisit-security`, when it is applied

### D50: what identifies a vault file

**Needs attention because**: it is cryptography in a stored format, and it decides whether the server can pass one file off
as another.
**Came up in**: `vault_format.md` open point 8; batch 229, Discovered row 2
**Decision**: each file's key and content are sealed to a `file_id` that is defined nowhere. The server's node id cannot be
it: a new file has none, and a conflict copy or a restore gets a new one without any client (so it would become
unreadable). AC-60 wants a swap of two files refused, so the client must also know which id to expect.

**Evidence**: `restrictions.md:35`; `acceptance_criteria.md:47`; ADR-007:24 (moves, restores and conflict copies keep
working); `src/components/02_tree/src/conflict.rs:143`; `src/components/02_tree/src/restore.rs` (`id: new_id(...)`);
`src/contracts/src/tree/model.rs:34-50` (a listing has the name but not the envelope);
`src/shared/names/src/conflict.rs:67-76` (the name is kept, a suffix is added, long names are cut); 20 `description.md:69`
(names are ciphertext, owner 2026-11-11); AZ-4011 AC-4; AZ-3954 AC-5; AZ-4026 AC-5; FT-N-15
**Not verified**: vault folders on the desktop; how clients list a vault file restored into `Restored`

| | A: a random id made by the client, kept in the encrypted name and with the file key | B: the same id, kept only with the file key |
|---|---|---|
| Reversible | yes until v1.2 ships; afterwards a new format version | the same |
| If it is wrong | forged data: the server could show one file's content under another name | that is already possible in B |
| Standard | a random object id in the sealed data is common; carrying it in the name is our own combination, so the review looks at it | common, but the id then proves nothing |
| Critical resource | none named; 16 bytes with the key, up to 16 bytes of the name's length | 16 bytes with the key |
| Automation | by itself | by itself |

**A in detail**: 16 random bytes from `RandomSource`, made when a file is added, kept for every later revision, rename and
move. The client decrypts the listed name, takes the id from it and opens the file with that id; the copy beside the file
key gives a clear error and rescues the content if a name is lost. `FileId` is an opaque type that comes only from "new
file" or "open name". Envelope: version 1, `file_id` 16, `chunk_size` 4, `plaintext_len` 8, nonce prefix 19, wrapped key
72 = 120 bytes, 182 bytes stored. Encrypted names need a task of their own (none exists); the exact bytes of a name are
decided there.

**Simplest alternative**: B. It lost because swapping two whole files goes unnoticed, against AC-60.

**What goes wrong → what happens**

| who or what is wrong, and in which direction | A | B |
|-----------------------------------------------|---|---|
| The server swaps the contents of two files | refused | opens, wrong content under the name |
| The server shows an older version of the same file | accepted (known limit R35) | the same |
| Two devices edit a file, the server makes a conflict copy | both open | both open |
| A file is restored from the trash | opens | opens |
| A name is damaged | content can still be rescued | opens |

**Recommendation**: A, decided by being the only one that refuses swapped files
**Second opinion**: a random client-made id in the encrypted name and in the envelope: agrees. It added the opaque type.
**Outcome**: A, owner, 2026-12-15
**Flagged**: AZ-4011, tagged `revisit-security`, when it is applied

### D51: how the recovery key is written

**Needs attention because**: people keep it on paper for years; a later change must still read the old form.
**Came up in**: `vault_format.md` open point 2; AZ-4010 AC-6; batch 229, Discovered row 3
**Decision**: "grouped base32 with a checksum" leaves the letters, groups, checksum and typing rules open.

**Evidence**: `vault_format.md` (Recovery key display); AZ-4010 AC-6; IT-19-10; recomputed on 2026-12-15: the example key
below, and 0 of 694,400 wrong letters and 0 of 21,339 swapped neighbours missed over 400 random keys

| | A: 56 characters in 14 groups of 4, easy to copy by hand | B: the same with standard base32 letters, no look-alike rule |
|---|---|---|
| Reversible | yes for the display; old paper copies must stay readable | the same |
| If it is wrong | outage: a key that cannot be typed back; a missed typo still opens nothing | more keys refused for reading O as 0 |
| Standard | Crockford base32; the checksum is our own use of BLAKE3, as in the key commitment | RFC 4648 |
| Critical resource | none named; a small encoder, no new library | the same |
| Automation | by itself, except writing it down | the same |

**A in detail**: 32 key bytes and 3 checksum bytes (BLAKE3 keyed with the key over a fixed text) are exactly 56 symbols of
`0-9 A-Z` without I, L, O, U. Example: `000G-40R4-0M30-E209-185G-R38E-1W81-24GK-2GAH-C5RR-34D1-P70X-3RFJ-2DYM`. Typing:
case, spaces, dashes and line breaks do not matter, O counts as 0, I and L as 1; anything but 56 symbols or a wrong
checksum is refused. `create_vault` reads its own text back before it returns. AZ-4010 AC-6 is reworded: a missing or
extra symbol is refused, a correct key with other grouping opens.

**What goes wrong → what happens**: a typing mistake is refused at once as a wrong recovery key (missed once in 16.8
million, and then nothing opens either); the key of another vault is refused when the vault is opened.
**Recommendation**: A, decided by the simpler use: fewer refused keys for the person, no more code
**Second opinion**: the same alphabet, checksum, length and groups: agrees
**Outcome**: A, owner, 2026-12-15
**Flagged**: no

### D52: the same passphrase on every system

**Needs attention because**: a vault made under one rule does not open under another.
**Came up in**: `vault_core_api.md` open point 3; batch 229, Discovered row 3
**Decision**: the key comes from the passphrase's bytes, and the same visible text can have different bytes: macOS may send
`й` as two characters, others as one. Today nothing evens that out.

**Evidence**: `vault_core_api.md:22`; `src/vault-core/src/passphrase.rs:15-29` (counts the input as given);
`src/shared/names/src/key.rs:40` (file names already use this library); measured 2026-12-15: 28 KB more compressed WASM
(83 KB raw), no `std`; the vault module is about 910 KB compressed today

| | A: even out the text first | B: use the bytes as typed |
|---|---|---|
| Reversible | no: a later change needs a new format version and the passphrase typed once | no, the same |
| If it is wrong | outage: the recovery key is needed | outage, and it happens in normal use |
| Standard | RFC 8265 (NFC, one kind of space); NIST SP 800-63B-4 also allows cutting spaces at the ends | none |
| Critical resource | none named; 28 KB in the web build | 0 |
| Automation | by itself | manual: the recovery key when a system differs |

**A in detail**: other kinds of space become a normal space, spaces and line breaks at both ends are cut, then Unicode NFC.
The length check, the strength check and Argon2id all use the result. Capitals still matter.

**What goes wrong → what happens**: a passphrase with Cyrillic or accented letters typed on another system opens under A
and may be refused under B; capitals, quotes turned curly by a keyboard and a wrong layout are refused under both. Plain
English passphrases without edge spaces are the same under both.
**Recommendation**: A, decided by automation: nobody needs the recovery key because of a different keyboard
**Second opinion**: the same three steps: agrees
**Outcome**: A, owner, 2026-12-15
**Flagged**: AZ-4010, tagged `revisit-security`, when it is applied

### D53: how a device notices that the server sent another vault, or another header of the same age

**Needs attention because**: it is a security check of the vault, and what a device remembers is stored on it.
**Came up in**: the independent review of batch 230 (findings 2 and 8)
**Decision**: a device remembers one number per vault, the header's counter, and refuses a lower one. Two cases pass:

1. The server sends the untouched header of **another** vault that has the same passphrase. An account has one vault, so
   this takes two accounts of one person, or a server set up again. The device opens it and shows it as the expected
   vault. New files are then encrypted for the wrong vault and stop opening when the right header comes back.
2. Two headers with the **same** counter. A person sets passphrase P2, the server stores it but reports an error, the
   person sets P3. Both have the same counter, so a dishonest server can later serve the one with P2. An honest server
   prevents this with `If-Match`.

**Evidence**: `src/vault-core/src/header.rs` `check_generation`, `unlock.rs`; `vault_core_api.md` (rows `unlock`,
`rewrap_header`, invariant on `pinned_generation`); ADR-007 "Construction"; AZ-4010 AC-3; IT-19-8; IT-20-2, IT-20-3 and
AT-20-1 step 4 (20 `tests.md`); `src/migrations/20261112100000_create_vault_table.up.sql:20` (one vault per account). No
client task stores the counter or says what a person does after a refusal (AZ-3954, AZ-4013, AZ-4014, AZ-4025 to AZ-4027
searched).
**Not verified**: whether the Android app has a store per account; when browsers delete page storage

| | A: remember which header it was | B: keep the number, every app compares the vault id itself | C: change nothing, write the two limits down |
|---|---|---|---|
| Reversible | yes; after v1.2 an old record costs one "first open" per device | yes | yes |
| If it is wrong | too strict: a good vault is refused until the person confirms; nothing is lost | files encrypted for the wrong vault, in the app that forgot the check | files encrypted for the wrong vault |
| Standard | the idea is (SSH `known_hosts`); the record is ours | the same idea, written three times | - |
| Critical resource | none named; 56 bytes per account and device | none named | none named |
| Automation | by itself, plus one manual step in rare cases: "this is a new vault" | the same manual step | none |

**A in detail**: the crate hands out a small record after a successful open or passphrase change: vault id 16, counter 8,
header seal 32. The app stores it per server address and account, never per vault id from a server answer, and gives it
back at the next open. Before Argon2id the crate refuses another vault id, a lower counter, and the same counter with
another seal. The app saves it only after the server accepted a change, and never replaces a newer one by an older one.
After a refusal the person can choose one separate action, "I made a new vault, or the server was restored from a
backup", which forgets the record. The header bytes and the server do not change. On the web a hostile server also
serves the page itself, so there the record helps against a mix-up, a changed database or an old backup.

**Simplest alternative**: B. It lost because the check would exist three times, after the key is already in memory, and
does nothing for case 2.

**What goes wrong → what happens**

| who or what is wrong, and in which direction | A | B | C |
|-----------------------------------------------|---|---|---|
| The server sends another vault's header | refused | refused if the app remembered to check | opens the wrong vault |
| The server sends an older header | refused | refused | refused |
| The server sends another header with the same counter | refused | accepted | accepted |
| The operator restores an old backup | refused until the person confirms | the same | the same, and no way out is specified |
| The device lost its record | like a first open | the same | the same |
| The answer to a passphrase change is lost | the next open sees the newer header and accepts it | the same | the same |

**Recommendation**: A, decided by losing no data and by having the check once, in the crate
**Second opinion**: one small opaque record of vault id, counter and seal, made and checked by the crate, stored per
account: the same as A; it also found that no client task stores anything today
**Outcome**: A, owner, 2026-12-16
**Whatever the answer**: AZ-3954 and AZ-4026 must say what a device stores, when, and what a person can do after a refusal

### D54: how long a file name in the vault can be, and how it is written down

**Needs attention because**: a stored format, cryptography, and a shorter name limit that people will notice
**Came up in**: AZ-4659; the owner decided on 2026-11-11 that names are ciphertext and on 2026-12-15 (D50) that a file's
name carries the file's id
**Decision**: the server takes names up to 255 bytes and puts up to 39 bytes of its own after them when it makes a conflict
copy, so 216 characters are safe for ours. What fits into them, and who has to change?

**Evidence**: `src/shared/names/src/{name,key,conflict}.rs`; the size check in
`src/migrations/20261106130000_create_tree_tables.up.sql:29`; `vault_format.md` Open point 9; AC-42, AC-60; FT-N-15;
NFT-SEC-43 step 5; IT-19-11.
**Checked here**: (1) A dot in a device label ("v1.2") makes the next copy take `.2)` for an extension and cut the encrypted
name: 16,994 of 100,000 simulated chains of 1 to 5 copies were unreadable, none once the label's dots become `_`. Every
option below needs that one-line change (`sanitise_label`); ordinary files without an extension have the same defect.
(2) The server keeps the case of a name and folds only the comparison key, so base64url is possible and carries 162 bytes
in 216 characters, against 135 in base32, the example of 20 `description.md` section 10. Two random names that differ
only in case do not occur (192 random bits each).
**Not verified**: names on a Windows path that is nearly full; desktop has no vault in v1.2

| | A: standard seal, 104 bytes | B: the file id inside the nonce, 120 bytes | C: full 255 bytes, the server stores longer names |
|---|---|---|---|
| Longest name | 104 Latin or 52 Ukrainian letters, extension included | 120 or 60 | 255 or 127 |
| Reversible | yes: a later format version can allow longer names, old names stay readable | the same | no: a wider column and longer names for every client |
| If it is wrong | a name must be shortened | the same; a repeated nonce would also show the difference of two names of one file | installed desktop apps leave such entries out; every reader of names has to be checked |
| Standard | the seal used everywhere else in the format | our own use of the nonce, one more point for the external review | as A |
| Critical resource | none named | none named | none named |
| Automation | one manual step: shorten a longer name (the app proposes a cut that keeps the extension) | the same | none |

**A in detail**: 216 characters of base64url without padding, for files and folders alike, so the server sees neither the
length nor the kind: version 1, nonce 24, sealed text 121 (file id 16, zeros for a folder; length 1; name padded with
zeros to 104), tag 16. Key `derive_key("sunnycloud vault names v1", vault_key)`; associated data `"file name"` or
`"folder name"`, then the vault id. The first 216 characters are the sealed name; what follows is the server's suffix,
returned apart and shown before the extension, so the server never chooses an extension. The parent folder is not bound
(R35).

**With every option**: the server cannot see that two files have the same name, so AC-42 (names unique per folder) holds in
a vault only through the apps: they warn before a name that is already listed, and two devices that race leave both files,
shown with ` (2)` on the screen only. Nothing is overwritten.

**Simplest alternative**: A is the simplest of the three. Without the change in the server only 152 characters are safe,
which leaves 56 bytes, 28 Ukrainian letters.

**What goes wrong → what happens**

| who or what is wrong, and in which direction | A | B | C |
|-----------------------------------------------|---|---|---|
| A name is too long | refused before anything is sent, with a proposal | the same | only above 255 bytes |
| The server changes, swaps or invents a name | refused | refused | refused |
| The server swaps the names of two folders, or sends an old name | accepted (R35) | accepted | accepted |
| Someone lengthens the server's suffix later | copies get unreadable names; a test in `sc_names` must catch it; the content stays readable | the same | the same |
| The server is older than the app | some copies of copies get unreadable names: both ship in one release | the same | long names are refused |

**Recommendation**: A, decided by the standard construction; B gains 8 Ukrainian letters for an own invention
**Second opinion**: B in base32 (93 bytes), with the id encrypted as its fallback (77 bytes); the same 216 characters, server
change, fixed length and handling of equal names. It did not consider base64url, which gives A more room than its own B
**Outcome**: A, owner, 2026-12-16

## Applied without asking

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| a | New vault files use 1 MiB chunks, a constant of `vault-core`, not a caller's choice; readers accept 64 KiB to 4 MiB | reversible: yes, every file states its own size (19 `description.md:47`); if wrong: nothing, it only changes speed and memory; standard: the bounds of AC-61; none named | change the constant | 2026-12-15 |

## Found on the way

- **No task builds encrypted names**, though the owner decided them on 2026-11-11 (20 `description.md:69`); ADR-007:58 and
  `vault_core_api.md` still call them undecided. Needed before the vault pages (AZ-3954, AZ-4026). Task: AZ-4659.
- **A file of exactly 100 MiB would be refused**: the server compares the encrypted size with 104,857,600
  (`src/components/03_transfer/src/vault_limit.rs:15`), and encryption adds 16 bytes per chunk. The server limit has to
  allow for that (AZ-3954 AC-4 expects 100 MiB to work). Task: AZ-4660.
- **Only the device that made a vault can find it**: no answer of the server names the vault of an account except the one
  to its creation. Task: AZ-4661.
- **The server takes plain files into a vault folder**: nothing checks that an upload, a folder or a new name under the vault
  root is encrypted (`src/components/03_transfer/src/commit.rs:117` passes `client_meta` through). The ordinary file page or
  a synced folder could so put readable files into the vault. Task: AZ-4662.
