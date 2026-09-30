part of 'shutter_control_deck.dart';

/// Paints the precision machined chassis ratchet guide slot track behind the lever.
class _ChassisRatchetGuidePainter extends CustomPainter {
  const _ChassisRatchetGuidePainter({required this.pivot});

  final Offset pivot;

  @override
  void paint(Canvas canvas, Size size) {
    const trackInnerR = 48.0;
    const trackOuterR = 64.0;
    const sweepStart = LayoutConstants.filmAdvanceLeverRestAngleRad - 0.08;
    const sweepEnd = LayoutConstants.filmAdvanceLeverRestAngleRad +
        LayoutConstants.filmAdvanceLeverSwingAngleRad +
        0.08;

    // Recessed milled chassis track sector
    final trackPath = Path()
      ..arcTo(
        Rect.fromCircle(center: pivot, radius: trackOuterR),
        sweepStart,
        sweepEnd - sweepStart,
        false,
      )
      ..arcTo(
        Rect.fromCircle(center: pivot, radius: trackInnerR),
        sweepEnd,
        sweepStart - sweepEnd,
        false,
      )
      ..close();

    canvas.drawPath(
      trackPath,
      Paint()
        ..color = FilmicColors.vulcaniteSurface.withValues(alpha: 0.70)
        ..style = PaintingStyle.fill,
    );

    // Milled track slot border lines
    final borderPaint = Paint()
      ..color = FilmicColors.seleniumSecondary.withValues(alpha: 0.28)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.8;
    canvas.drawPath(trackPath, borderPaint);

    // Detent tick marks and micro indices
    final detentAngles = <double>[
      LayoutConstants.filmAdvanceLeverRestAngleRad,
      LayoutConstants.filmAdvanceLeverRestAngleRad +
          (LayoutConstants.filmAdvanceLeverSwingAngleRad * 0.45),
      LayoutConstants.filmAdvanceLeverRestAngleRad +
          LayoutConstants.filmAdvanceLeverSwingAngleRad,
    ];
    final detentLabels = const <String>['S', 'C', 'BKT'];

    final tickPaint = Paint()
      ..color = FilmicColors.brassDialAccent.withValues(alpha: 0.55)
      ..strokeWidth = 1.0
      ..strokeCap = StrokeCap.round;

    for (var i = 0; i < detentAngles.length; i++) {
      final angle = detentAngles[i];
      final pInner = pivot +
          Offset(math.cos(angle) * (trackInnerR + 2.0),
              math.sin(angle) * (trackInnerR + 2.0));
      final pOuter = pivot +
          Offset(math.cos(angle) * (trackOuterR - 2.0),
              math.sin(angle) * (trackOuterR - 2.0));
      canvas.drawLine(pInner, pOuter, tickPaint);

      // Draw engraved index letter at the outer perimeter
      final pText = pivot +
          Offset(math.cos(angle) * (trackOuterR + 7.5),
              math.sin(angle) * (trackOuterR + 7.5));
      final textSpan = TextSpan(
        text: detentLabels[i],
        style: const TextStyle(
          color: FilmicColors.seleniumSecondary,
          fontSize: 7.0,
          fontWeight: FontWeight.w700,
          fontFamily: 'Roboto',
        ),
      );
      final textPainter = TextPainter(
        text: textSpan,
        textDirection: TextDirection.ltr,
      )..layout();
      textPainter.paint(
        canvas,
        pText - Offset(textPainter.width * 0.5, textPainter.height * 0.5),
      );
    }
  }

  @override
  bool shouldRepaint(covariant _ChassisRatchetGuidePainter oldDelegate) =>
      oldDelegate.pivot != pivot;
}

/// Paints the Leica M-style sculpted brass/chrome film-advance thumb lever with
/// coaxial mounting under the button bezel, chamfered metallic edges, and knurled vulcanite tip.
class _FilmAdvanceLeverPainter extends CustomPainter {
  const _FilmAdvanceLeverPainter({
    required this.pivot,
    required this.angleRad,
    required this.windProgress,
  });

  final Offset pivot;
  final double angleRad;
  final double windProgress;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.save();
    canvas.translate(pivot.dx, pivot.dy);
    canvas.rotate(angleRad);

    final metalAccent = Color.lerp(
      FilmicColors.silverHalidePrimary,
      FilmicColors.brassDialAccent,
      0.30 + (windProgress * 0.70),
    )!;

    // Coaxial collar ring seated beneath the shutter button
    final collarPaint = Paint()
      ..color = metalAccent.withValues(alpha: 0.65)
      ..style = PaintingStyle.fill;
    canvas.drawCircle(Offset.zero, 31.0, collarPaint);

    // Sculpted tapered metal arm radiating from beneath the button collar
    final armPath = Path()
      ..moveTo(26.0, -4.5)
      ..lineTo(56.0, -3.2)
      ..lineTo(56.0, 3.2)
      ..lineTo(26.0, 4.5)
      ..close();

    // Subtle metallic drop shadow onto chassis
    canvas.drawShadow(armPath, Colors.black, 3.0, false);

    canvas.drawPath(
      armPath,
      Paint()
        ..color = Color.lerp(
          FilmicColors.silverHalidePrimary,
          FilmicColors.brassDialAccent,
          0.20 + (windProgress * 0.60),
        )!
        ..style = PaintingStyle.fill,
    );

    // Beveled highlight along top edge of arm
    final highlightPaint = Paint()
      ..color = metalAccent
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.0;
    canvas.drawLine(const Offset(26.0, -4.5), const Offset(56.0, -3.2), highlightPaint);

    // Articulated contoured vulcanite thumb tip with grip fluting
    final tipRect = RRect.fromRectAndRadius(
      const Rect.fromLTWH(53.0, -6.5, 19.0, 13.0),
      const Radius.circular(3.5),
    );

    // Vulcanite finger cradle surface
    canvas.drawRRect(
      tipRect,
      Paint()
        ..color = FilmicColors.obsidianChassis
        ..style = PaintingStyle.fill,
    );

    // Machined outer metal bezel rim around thumb tip
    canvas.drawRRect(
      tipRect,
      Paint()
        ..color = metalAccent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.2,
    );

    // 4 tactile vertical knurl ridges on the thumb cradle
    final knurlPaint = Paint()
      ..color = metalAccent.withValues(alpha: 0.85)
      ..strokeWidth = 1.0;
    for (final kx in const <double>[57.5, 61.0, 64.5, 68.0]) {
      canvas.drawLine(Offset(kx, -4.0), Offset(kx, 4.0), knurlPaint);
    }

    // Pivot screw fastener at the arm shoulder
    final screwPaint = Paint()
      ..color = FilmicColors.obsidianChassis
      ..style = PaintingStyle.fill;
    canvas.drawCircle(const Offset(32.0, 0.0), 2.2, screwPaint);
    canvas.drawCircle(
      const Offset(32.0, 0.0),
      2.2,
      Paint()
        ..color = metalAccent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.8,
    );

    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _FilmAdvanceLeverPainter oldDelegate) =>
      oldDelegate.pivot != pivot ||
      oldDelegate.angleRad != angleRad ||
      oldDelegate.windProgress != windProgress;
}

class _FilmLabLauncherButton extends StatelessWidget {
  const _FilmLabLauncherButton({
    required this.stockCode,
    required this.isoSpeed,
    required this.accentColor,
    required this.onTap,
  });

  final String stockCode;
  final int isoSpeed;
  final Color accentColor;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: 112.0,
      child: Align(
        alignment: Alignment.centerRight,
        child: InkWell(
          key: const Key('workspace_nav_filmLab'),
          borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
          onTap: onTap,
          child: Container(
            height: 40.0,
            padding: const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space8,
              vertical: LayoutConstants.space4,
            ),
            decoration: BoxDecoration(
              color: FilmicColors.vulcaniteSurface,
              borderRadius: BorderRadius.circular(LayoutConstants.radiusSmall),
              border: Border.all(color: FilmicColors.hairlineDivider),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                // Canister color DX tab
                Container(
                  width: 3.5,
                  height: 24.0,
                  decoration: BoxDecoration(
                    color: accentColor,
                    borderRadius: BorderRadius.circular(2.0),
                  ),
                ),
                const SizedBox(width: LayoutConstants.space6),
                Flexible(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text(
                        stockCode,
                        overflow: TextOverflow.ellipsis,
                        style: FilmicTheme.captionMonoStyle.copyWith(
                          color: FilmicColors.silverHalidePrimary,
                          fontSize: 11.0,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                      Text(
                        'ASA $isoSpeed',
                        overflow: TextOverflow.ellipsis,
                        style: FilmicTheme.microEngravedStyle.copyWith(
                          color: FilmicColors.seleniumSecondary,
                          fontSize: 8.5,
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: LayoutConstants.space4),
                const Icon(
                  Icons.tune,
                  size: 13.0,
                  color: FilmicColors.brassDialAccent,
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
