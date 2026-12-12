import 'dart:io';

import 'package:flutter/material.dart';

import 'src/app.dart';
import 'src/licences.dart';
import 'src/ui/android_settings.dart';

void main() {
  registerNotices();
  runApp(
    SunnyCloudApp(
      platform: Platform.isAndroid
          ? const PlatformParts(settingsSections: androidSettingsSections)
          : const PlatformParts(),
    ),
  );
}
