import 'package:flutter/material.dart';

import '../backup_status.dart';

/// 1208 → `1,208`.
String count(int n) => n.toString().replaceAllMapped(RegExp(r'\B(?=(\d{3})+$)'), (_) => ',');

/// `1 gone, 2 names refused by the server`
String skippedReasons(SkippedCounts skipped) => [
  if (skipped.gone > 0) '${count(skipped.gone)} gone',
  if (skipped.name > 0) '${count(skipped.name)} ${skipped.name == 1 ? 'name' : 'names'} refused by the server',
  if (skipped.size > 0) '${count(skipped.size)} too large',
  if (skipped.failed > 0) '${count(skipped.failed)} failed',
].join(', ');

/// Decimal units, as the web app shows storage.
String bytes(int n) {
  const units = ['B', 'kB', 'MB', 'GB', 'TB', 'PB'];
  var value = n.toDouble();
  var unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit++;
  }
  final text = value >= 100 || unit == 0 ? value.toStringAsFixed(0) : value.toStringAsFixed(1);
  return '${text.endsWith('.0') ? text.substring(0, text.length - 2) : text} ${units[unit]}';
}

/// `Last backup today at 14:32`, in the phone's own time format.
String lastBackup(BuildContext context, DateTime at, DateTime now) {
  final time = TimeOfDay.fromDateTime(at).format(context);
  final days = DateUtils.dateOnly(now).difference(DateUtils.dateOnly(at)).inHours / 24;
  final day = switch (days.round()) {
    <= 0 => 'today',
    1 => 'yesterday',
    _ => 'on ${MaterialLocalizations.of(context).formatMediumDate(at)}',
  };
  return 'Last backup $day at $time';
}
