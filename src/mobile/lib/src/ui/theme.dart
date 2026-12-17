import 'package:flutter/material.dart';

/// The semantic colours of `ui_mockups/DESIGN.md` section 2, one set for each theme.
class SunnyTokens extends ThemeExtension<SunnyTokens> {
  const SunnyTokens({
    required this.page,
    required this.surface,
    required this.raised,
    required this.sunken,
    required this.text,
    required this.textSecondary,
    required this.border,
    required this.borderStrong,
    required this.action,
    required this.onAction,
    required this.actionSubtle,
    required this.onActionSubtle,
    required this.sunFill,
    required this.onSun,
    required this.success,
    required this.warning,
    required this.warningFill,
    required this.onWarningFill,
    required this.danger,
    required this.dangerFill,
    required this.onDangerFill,
  });

  static const light = SunnyTokens(
    page: Color(0xFFE9ECF0),
    surface: Color(0xFFF5F6F8),
    raised: Color(0xFFFFFFFF),
    sunken: Color(0xFFDFE3E8),
    text: Color(0xFF16181B),
    textSecondary: Color(0xFF4F5763),
    border: Color(0xFFD3D8DF),
    borderStrong: Color(0xFF868E9B),
    action: Color(0xFF2257CC),
    onAction: Color(0xFFFFFFFF),
    actionSubtle: Color(0xFFDCE7FD),
    onActionSubtle: Color(0xFF1B3F91),
    sunFill: Color(0xFFFFD95A),
    onSun: Color(0xFF3A2C00),
    success: Color(0xFF17703F),
    warning: Color(0xFFB4410B),
    warningFill: Color(0xFFFDEBDD),
    onWarningFill: Color(0xFF8F3409),
    danger: Color(0xFFB42318),
    dangerFill: Color(0xFFFDE7E5),
    onDangerFill: Color(0xFF912018),
  );

  static const dark = SunnyTokens(
    page: Color(0xFF16181B),
    surface: Color(0xFF1E2125),
    raised: Color(0xFF262A2F),
    sunken: Color(0xFF30353B),
    text: Color(0xFFE9ECF0),
    textSecondary: Color(0xFFA4ABB5),
    border: Color(0xFF30353B),
    borderStrong: Color(0xFF757C87),
    action: Color(0xFF5B95F8),
    onAction: Color(0xFF0B1426),
    actionSubtle: Color(0xFF1C2A44),
    onActionSubtle: Color(0xFFB9D1FC),
    sunFill: Color(0xFFFFC72C),
    onSun: Color(0xFF2A1F00),
    success: Color(0xFF5BD39A),
    warning: Color(0xFFFF9F66),
    warningFill: Color(0xFF3A2216),
    onWarningFill: Color(0xFFFFB98F),
    danger: Color(0xFFFF7A70),
    dangerFill: Color(0xFF3D1C1C),
    onDangerFill: Color(0xFFFF9A92),
  );

  final Color page;
  final Color surface;
  final Color raised;
  final Color sunken;
  final Color text;
  final Color textSecondary;
  final Color border;
  final Color borderStrong;
  final Color action;
  final Color onAction;
  final Color actionSubtle;
  final Color onActionSubtle;
  final Color sunFill;
  final Color onSun;
  final Color success;
  final Color warning;
  final Color warningFill;
  final Color onWarningFill;
  final Color danger;
  final Color dangerFill;
  final Color onDangerFill;

  @override
  SunnyTokens copyWith() => this;

  /// The themes switch at once: the design has no in-between colours.
  @override
  SunnyTokens lerp(SunnyTokens? other, double t) => t < 0.5 ? this : other ?? this;
}

extension SunnyTheme on BuildContext {
  SunnyTokens get tokens => Theme.of(this).extension<SunnyTokens>()!;
  TextTheme get texts => Theme.of(this).textTheme;
}

ThemeData sunnyTheme(Brightness brightness) {
  final t = brightness == Brightness.light ? SunnyTokens.light : SunnyTokens.dark;
  final scheme = ColorScheme.fromSeed(seedColor: t.action, brightness: brightness).copyWith(
    primary: t.action,
    onPrimary: t.onAction,
    tertiary: t.sunFill,
    onTertiary: t.onSun,
    surface: t.page,
    onSurface: t.text,
    onSurfaceVariant: t.textSecondary,
    outline: t.borderStrong,
    outlineVariant: t.border,
    error: t.danger,
  );
  const pill = StadiumBorder();
  return ThemeData(
    colorScheme: scheme,
    fontFamily: 'Manrope',
    scaffoldBackgroundColor: t.page,
    extensions: [t],
    textTheme: _texts(t),
    appBarTheme: AppBarTheme(
      toolbarHeight: 56,
      backgroundColor: t.page,
      surfaceTintColor: Colors.transparent,
      titleTextStyle: _style(t.text, 22, 700, 1.25, -0.01),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        minimumSize: const Size.fromHeight(48),
        shape: pill,
        textStyle: _style(null, 16, 650, 1.25, 0),
      ),
    ),
    navigationBarTheme: NavigationBarThemeData(
      height: 72,
      backgroundColor: t.surface,
      surfaceTintColor: Colors.transparent,
      indicatorColor: t.sunFill,
      iconTheme: WidgetStateProperty.resolveWith(
        (states) => IconThemeData(color: states.contains(WidgetState.selected) ? t.onSun : t.textSecondary),
      ),
      labelTextStyle: WidgetStateProperty.resolveWith((states) {
        final selected = states.contains(WidgetState.selected);
        return _style(selected ? t.text : t.textSecondary, 12, selected ? 750 : 650, 1.3, 0);
      }),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: t.raised,
      errorMaxLines: 4,
      enabledBorder: _field(t.borderStrong, 1),
      focusedBorder: _field(t.action, 2),
      errorBorder: _field(t.danger, 1),
      focusedErrorBorder: _field(t.danger, 2),
      disabledBorder: _field(t.border, 1),
    ),
  );
}

OutlineInputBorder _field(Color color, double width) => OutlineInputBorder(
  borderRadius: BorderRadius.circular(6),
  borderSide: BorderSide(color: color, width: width),
);

TextTheme _texts(SunnyTokens t) => TextTheme(
  headlineMedium: _style(t.text, 28, 750, 1.2, 0), // the big number
  titleLarge: _style(t.text, 20, 700, 1.3, 0), // H2
  titleMedium: _style(t.text, 15, 700, 1.4, 0), // a row in bold
  bodyLarge: _style(t.text, 16, 450, 1.5, 0), // body, and what is typed into a field
  bodyMedium: _style(t.text, 15, 500, 1.4, 0), // a row
  bodySmall: _style(t.textSecondary, 14, 450, 1.45, 0.005), // small
  labelSmall: _style(t.textSecondary, 12, 700, 1.3, 0.06), // label, shown in capitals
);

/// [weight] is the value of the font's weight axis, so the design's 450 and 650 are drawn as such. [tracking] is in em.
TextStyle _style(Color? color, double size, double weight, double height, double tracking) => TextStyle(
  fontFamily: 'Manrope',
  color: color,
  fontSize: size,
  height: height,
  letterSpacing: tracking * size,
  fontWeight: FontWeight.values[((weight / 100).round() - 1).clamp(0, 8)],
  fontVariations: [FontVariation.weight(weight)],
  fontFeatures: const [FontFeature.tabularFigures()],
);
