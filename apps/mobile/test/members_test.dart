import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:stamps_kitchen/planning/setup.dart';

void main() {
  testWidgets('Review the seven-day split and edit a bilingual draft', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await tester.pumpWidget(const MaterialApp(home: PlanningSetup()));
    Future<void> press(String text) async {
      final target = find.text(text);
      await tester.ensureVisible(target);
      await tester.pumpAndSettle();
      await tester.tap(target);
      await tester.pumpAndSettle();
    }

    await tester.enterText(find.byType(TextField), '٥٠');
    await press('راجع الميزانية');
    expect(find.text('7.142 د.ك'), findsOneWidget);
    expect(find.text('0.006 د.ك'), findsOneWidget);
    await press('إضافة أفراد البيت');
    await tester.enterText(find.byKey(const ValueKey('member-0')), '  Saleh  ');
    await press('English');
    await press('Confirm members');
    expect(find.text('Saleh'), findsOneWidget);
    expect(find.text('Person 4'), findsOneWidget);
    await press('Edit members');
    await tester.enterText(find.byKey(const ValueKey('member-0')), 'Cancelled');
    await tester.tap(find.byType(BackButton));
    await tester.pumpAndSettle();
    expect(find.text('Saleh'), findsOneWidget);
    expect(find.text('Cancelled'), findsNothing);
  });
}
