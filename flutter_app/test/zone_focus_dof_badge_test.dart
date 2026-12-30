import 'package:filmic/src/core/models/focus_exposure_hud_state.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/viewfinder/zone_focus_dof_badge.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

const Key _badgeKey = Key('zone_focus_dof_badge');

Future<void> _pumpBadge(
  WidgetTester tester,
  DepthOfFieldZone zone, {
  required bool isAutoFocus,
}) {
  return tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: Align(
          alignment: Alignment.topLeft,
          child: ZoneFocusDofBadge(
            dofZone: zone,
            isAutoFocus: isAutoFocus,
            onSnapHyperfocal: () {},
          ),
        ),
      ),
    ),
  );
}

void main() {
  const near = DepthOfFieldZone(
    nearLimitM: 1.14,
    farLimitM: 1.27,
    hyperfocalDistanceM: 21.16,
  );
  const far = DepthOfFieldZone(
    nearLimitM: 10.4,
    farLimitM: 18.75,
    hyperfocalDistanceM: 21.16,
  );

  testWidgets('autofocus omits redundant AF badge in resting viewfinder', (
    tester,
  ) async {
    await _pumpBadge(tester, near, isAutoFocus: true);
    expect(tester.getSize(find.byKey(_badgeKey)), equals(Size.zero));
    expect(find.byType(DepthOfFieldZoneVectorIcon), findsNothing);
    expect(find.text(near.summaryLabel), findsNothing);

    await _pumpBadge(tester, far, isAutoFocus: true);
    expect(tester.getSize(find.byKey(_badgeKey)), equals(Size.zero));
    expect(find.byType(DepthOfFieldZoneVectorIcon), findsNothing);
    expect(find.text(far.summaryLabel), findsNothing);
  });

  testWidgets('manual focus shows the zone with a stable width', (
    tester,
  ) async {
    await _pumpBadge(tester, near, isAutoFocus: false);
    expect(find.text(near.summaryLabel), findsOneWidget);
    final nearSize = tester.getSize(find.byKey(_badgeKey));

    await _pumpBadge(tester, far, isAutoFocus: false);
    expect(find.text(far.summaryLabel), findsOneWidget);
    expect(
      tester.getSize(find.byKey(_badgeKey)),
      nearSize,
      reason: 'changing digits must not reflow the lens chrome row',
    );
  });
}
