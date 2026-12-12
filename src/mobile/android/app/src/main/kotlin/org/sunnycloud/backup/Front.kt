package org.sunnycloud.backup

/** What only the app's screen can do for the status channel: system dialogs, system settings and the share sheet. */
interface Front {
    fun ask(permissions: Permissions)

    /** The system's list of apps whose battery use is optimised; the app asks for no exemption itself (Play policy). */
    fun openBatterySettings()

    /** Asks the user whether the diagnostics may leave the app; [answer] gets the choice on the main thread. */
    fun confirmExport(answer: (Boolean) -> Unit)

    /** The share sheet with [text]; the user picks where it goes. */
    fun share(text: String)
}
