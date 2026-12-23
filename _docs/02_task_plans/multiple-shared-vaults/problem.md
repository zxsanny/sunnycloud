# Several vaults, each shared on its own

Owner, 2026-12-22: "Vault should be Vaults. And server can have multiple vaults, and one can create, and share with others vaults".
Address, same day: "each vault has id, and opening new vault would edit url. Just vaults would be https://drive.zxsanny.com/vaults",
then "so specific vault would be /vaults/{vaultID}".

Today an account has one vault. Everyone it is shared with knows its passphrase, so a person cannot keep one vault private and share
another. Sharing itself is built (ADR-021), but it is started from the row menu on the Files page only.

Done when a person makes a second vault, shares it from the Vaults page, and the member opens it while the first vault stays private.
