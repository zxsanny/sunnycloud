import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../backup_channel.dart';
import '../backup_status.dart';

/// Why the backup waits, in the words of the status screen.
class PauseText {
  const PauseText(this.chip, this.icon, this.text);

  factory PauseText.of(PauseReason reason, {String? serverText}) => switch (reason) {
    PauseReason.quotaExceeded => const PauseText(
      'Storage full',
      LucideIcons.database,
      'There is no room left for your photos on the server. Free up space or ask your admin for more. '
          'Backup tries again on its next run.',
    ),
    PauseReason.noNetwork => const PauseText(
      'No connection',
      LucideIcons.wifiOff,
      'Backup goes on when the phone has a connection again.',
    ),
    PauseReason.meteredNetwork => const PauseText(
      'Waiting for Wi-Fi',
      LucideIcons.wifi,
      'Backup goes on when the phone is on Wi-Fi. You can change this in Settings.',
    ),
    PauseReason.permissionDenied => const PauseText(
      'No access',
      LucideIcons.pause,
      "sunnycloud can't see your photos and videos. Allow access so it can back them up.",
    ),
    PauseReason.limitedAccess => const PauseText(
      'Limited access',
      LucideIcons.image,
      'sunnycloud sees only the photos you picked.',
    ),
    PauseReason.serverRejectedName => const PauseText(
      'Name refused',
      LucideIcons.fileX,
      "The server refused the name of this phone's folder.",
    ),
    // The server's own words, as the contract asks.
    PauseReason.upgradeRequired => PauseText(
      'Update needed',
      LucideIcons.download,
      serverText ?? 'This version of the app is too old for the server.',
    ),
    PauseReason.accountNotActive => const PauseText(
      'Account not active',
      LucideIcons.userX,
      'Your account on the server is not active. Ask your admin.',
    ),
    PauseReason.signedOut => const PauseText(
      'Signed out',
      LucideIcons.logOut,
      'Sign in again to go on with the backup.',
    ),
  };

  final String chip;
  final IconData icon;
  final String text;
}

/// What the user reads when a command failed.
String errorText(Object error) => switch (error) {
  HttpsRequired() => 'Use an address that starts with https://. sunnycloud does not sign in over plain HTTP.',
  InvalidServerUrl() => 'This is not a server address. It looks like https://cloud.example.com.',
  ServerUnreachable() => 'The server does not answer. Check the address and your connection.',
  UpgradeRequired(:final message) => message,
  Cancelled() => 'You came back without signing in.',
  Declined() => 'Nothing was shared.',
  InvalidCode() => 'The sign-in took too long. Try again.',
  NotAllowed(reason: 'NoBrowser') => 'This phone has no browser. Install one to sign in.',
  NotAllowed() => 'The phone does not allow this now. Open the app and try again.',
  SessionStoreUnavailable() => 'The phone could not remove the sign-in. Try again.',
  _ => 'Something went wrong. Try again.',
};
