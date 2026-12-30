import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/widgets/filmic_edge_fade_mask.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('FilmicEdgeFadeMask & DialPadding Unit & Widget Tests', () {
    testWidgets(
      'HorizontalEdgeFadeMask renders child inside ShaderMask with default stops',
      (tester) async {
        const childKey = Key('horizontal_child');

        await tester.pumpWidget(
          const MaterialApp(
            home: Scaffold(
              body: HorizontalEdgeFadeMask(
                child: SizedBox(key: childKey, width: 200, height: 50),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.byType(HorizontalEdgeFadeMask), findsOneWidget);
        expect(find.byType(ShaderMask), findsOneWidget);
        expect(find.byKey(childKey), findsOneWidget);

        final shaderMask = tester.widget<ShaderMask>(find.byType(ShaderMask));
        expect(shaderMask.blendMode, equals(BlendMode.dstIn));
      },
    );

    testWidgets('HorizontalEdgeFadeMask accepts custom stops', (tester) async {
      const customStops = <double>[0.0, 0.05, 0.95, 1.0];

      await tester.pumpWidget(
        const MaterialApp(
          home: Scaffold(
            body: HorizontalEdgeFadeMask(
              stops: customStops,
              child: Text('Custom Stops'),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final mask = tester.widget<HorizontalEdgeFadeMask>(
        find.byType(HorizontalEdgeFadeMask),
      );
      expect(mask.stops, equals(customStops));
    });

    testWidgets(
      'VerticalEdgeFadeMask renders child inside ShaderMask with vertical gradient',
      (tester) async {
        const childKey = Key('vertical_child');

        await tester.pumpWidget(
          const MaterialApp(
            home: Scaffold(
              body: VerticalEdgeFadeMask(
                child: SizedBox(key: childKey, width: 100, height: 300),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.byType(VerticalEdgeFadeMask), findsOneWidget);
        expect(find.byType(ShaderMask), findsOneWidget);
        expect(find.byKey(childKey), findsOneWidget);

        final mask = tester.widget<VerticalEdgeFadeMask>(
          find.byType(VerticalEdgeFadeMask),
        );
        expect(mask.stops, equals(LayoutConstants.verticalEdgeFadeShaderStops));
      },
    );

    testWidgets(
      'FilmicDialRowPadding wraps child with correct horizontal and vertical padding',
      (tester) async {
        const childKey = Key('dial_content');
        const customVertical = 8.0;

        await tester.pumpWidget(
          const MaterialApp(
            home: Scaffold(
              body: FilmicDialRowPadding(
                verticalPadding: customVertical,
                child: SizedBox(key: childKey),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.byType(FilmicDialRowPadding), findsOneWidget);
        expect(find.byKey(childKey), findsOneWidget);

        final paddingWidget = tester.widget<Padding>(find.byType(Padding));
        expect(
          paddingWidget.padding,
          equals(
            const EdgeInsets.symmetric(
              horizontal: LayoutConstants.space12,
              vertical: customVertical,
            ),
          ),
        );
      },
    );
  });
}
