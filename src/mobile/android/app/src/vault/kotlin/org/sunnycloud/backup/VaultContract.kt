package org.sunnycloud.backup

/** Names of `contracts/17_android_app/vault_channel.md`; the Dart side keeps the same strings. */
object VaultCommands {
    const val CHANNEL = "org.sunnycloud.backup/vault"
    const val STATUS = "org.sunnycloud.backup/vault_status"
    const val STATE = "state"
    const val SUGGEST_PASSPHRASE = "suggestPassphrase"
    const val CREATE = "create"
    const val RECOVERY_KEY_CLOSED = "recoveryKeyClosed"
    const val UNLOCK = "unlock"
    const val UNLOCK_WITH_RECOVERY = "unlockWithRecovery"
    const val FORGET_KNOWN_VAULT = "forgetKnownVault"
    const val LIST = "list"
    const val RENAME = "rename"
    const val DELETE = "delete"
    const val ADD_FILE = "addFile"
    const val SAVE_FILE = "saveFile"
    const val CANCEL_TRANSFER = "cancelTransfer"
    const val LOCK = "lock"
}

object VaultFields {
    const val OPEN = "open"
    const val TRANSFERS = "transfers"
    const val ID = "id"
    const val NAME = "name"
    const val ADDING = "adding"
    const val DONE = "done"
    const val TOTAL = "total"
    const val STATE = "state"
    const val ROOT = "root"
    const val MAX_FILE_BYTES = "max_file_bytes"
    const val PASSPHRASE = "passphrase"
    const val RECOVERY_KEY = "recovery_key"
    const val FOLDER = "folder"
    const val PLAIN_NAME = "plain_name"
    const val SIZE = "size"
    const val UPDATED_AT = "updated_at"
    const val LIMIT = "limit"
    const val MESSAGE = "message"
    const val FIELD = "field"
}
