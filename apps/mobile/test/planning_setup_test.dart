import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:stamps_kitchen/planning/budget.dart';
import 'package:stamps_kitchen/planning/setup.dart';

void main() {
  test('KWD amounts preserve fils', () {
    expect(parseKwd('١٢٠٫٥٠١'), 120501);
    expect(parseKwd('۰.۰۰۱'), 1);
    expect(parseKwd(' 15.5 '), 15500);
    expect(parseKwd('0'), 0);
    for (final input in [
      '',
      '-1',
      '1.0001',
      '1,200',
      '1e3',
      '9007199254740.992',
    ]) {
      expect(parseKwd(input), isNull);
    }
    for (var days = 1; days <= 30; days++) {
      final draft = BudgetDraft(10003, days, 4);
      expect(draft.dailyFils * days + draft.remainder, draft.fils);
      expect(draft.remainder, lessThan(days));
    }
  });

  testWidgets('Switch language, validate, review and edit', (tester) async {
    await tester.pumpWidget(const MaterialApp(home: PlanningSetup()));
    expect(
      Directionality.of(tester.element(find.byType(Scaffold))),
      TextDirection.rtl,
    );
    await tester.tap(find.text('English'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Review budget'));
    await tester.pumpAndSettle();
    expect(find.text('Enter an amount such as 120.500'), findsOneWidget);
    await tester.enterText(find.byType(TextField), '١٠٫٠٠٣');
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Increase Days'));
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.text('Review budget'));
    await tester.tap(find.text('Review budget'));
    await tester.pumpAndSettle();
    expect(find.text('1.250 KWD'), findsOneWidget);
    expect(find.text('0.003 KWD'), findsOneWidget);
    final editButton = find.widgetWithText(TextButton, 'Edit');
    await tester.ensureVisible(editButton);
    await tester.pumpAndSettle();
    expect(editButton.hitTestable(), findsOneWidget);
    await tester.tap(editButton);
    await tester.pumpAndSettle();
    expect(find.byType(TextField), findsOneWidget);
    expect(
      tester.widget<TextField>(find.byType(TextField)).controller!.text,
      '10.003',
    );
    expect(find.text('8'), findsOneWidget);
  });
}
