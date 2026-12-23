import 'package:flutter/material.dart';

import 'theme.dart';

/// The sun behind the cloud, drawn as in the web app (a 32 by 32 view box).
class BrandMark extends StatelessWidget {
  const BrandMark({super.key});

  @override
  Widget build(BuildContext context) => CustomPaint(
    size: const Size.square(28),
    painter: _MarkPainter(sun: _sun(Theme.of(context).brightness), cloud: context.tokens.action),
  );

  /// On light ground one step darker than the fill colour, as a shape without an outline.
  static Color _sun(Brightness brightness) =>
      brightness == Brightness.light ? const Color(0xFFF2B705) : const Color(0xFFFFC72C);
}

class _MarkPainter extends CustomPainter {
  const _MarkPainter({required this.sun, required this.cloud});

  final Color sun;
  final Color cloud;

  static final _cloud = Path()
    ..moveTo(9, 26)
    ..arcToPoint(const Offset(8.3, 14.04), radius: const Radius.circular(6))
    ..arcToPoint(const Offset(23.6, 15.6), radius: const Radius.circular(8))
    ..arcToPoint(const Offset(23, 26), radius: const Radius.circular(5.2))
    ..close();

  static final _beams = Path()
    ..moveTo(15.3, 6.3)
    ..lineTo(13.4, 4.4)
    ..moveTo(20.5, 4.1)
    ..lineTo(20.5, 1.5)
    ..moveTo(25.7, 6.3)
    ..lineTo(27.6, 4.4)
    ..moveTo(27.9, 11.5)
    ..lineTo(30.5, 11.5);

  @override
  void paint(Canvas canvas, Size size) {
    canvas
      ..scale(size.width / 32)
      ..drawCircle(const Offset(20.5, 11.5), 5.5, Paint()..color = sun)
      ..drawPath(
        _beams,
        Paint()
          ..color = sun
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.8
          ..strokeCap = StrokeCap.round,
      )
      ..drawPath(_cloud, Paint()..color = cloud);
  }

  @override
  bool shouldRepaint(_MarkPainter old) => old.sun != sun || old.cloud != cloud;
}
