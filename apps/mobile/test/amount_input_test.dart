import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:stamps_kitchen/planning/amount_input.dart';
import 'package:stamps_kitchen/planning/budget.dart';
import 'package:stamps_kitchen/planning/setup.dart';

void main() {
  test('Preserve keystrokes, paste and selection while parsing exact fils', () {
    const formatter = AmountInput();
    for (final text in ['123.450', '١٢٣٫٤٥٠', '١2۳٫4٥０', '۱۲۳٫۴۵۰']) {
      final input = TextEditingValue(
        text: text,
        selection: const TextSelection.collapsed(offset: 2),
      );
      final edited = formatter.formatEditUpdate(TextEditingValue.empty, input);
      expect(edited, input);
      expect(parseKwd(displayNumber(edited.text, false)), 123450);
      for (final bad in ['!', '@', '-30', '1,200', '1.2.3', '1.2345', '8a9']) {
        expect(
          formatter.formatEditUpdate(edited, TextEditingValue(text: bad)),
          edited,
        );
      }
    }
    expect(displayNumber('7.142 د.ك', true), '٧٫١٤٢ د.ك');
  });

  testWidgets('The keyboard controls entered digits in either interface', (
    tester,
  ) async {
    await tester.pumpWidget(const MaterialApp(home: PlanningSetup()));
    final field = find.byType(TextField);
    String amount() => tester.widget<TextField>(field).controller!.text;
    await tester.enterText(field, '123.450');
    await tester.pumpAndSettle();
    expect(amount(), '123.450');
    await tester.tap(find.text('English'));
    await tester.pumpAndSettle();
    expect(amount(), '123.450');
    await tester.enterText(field, '٥٠٫٠٠٦');
    await tester.pumpAndSettle();
    expect(amount(), '٥٠٫٠٠٦');
    await tester.tap(find.byKey(const ValueKey('budget-keypad')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('digit-style')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Use amount'));
    await tester.pumpAndSettle();
    expect(amount(), '٥٠٫٠٠٦');
    await tester.tap(find.byKey(const ValueKey('budget-keypad')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Clear'));
    await tester.pumpAndSettle();
    for (final key in ['5', '0', '.', '0', '0', '6', 'back', '7']) {
      await tester.tap(find.byKey(ValueKey('amount-$key')));
      await tester.pumpAndSettle();
    }
    await tester.tap(find.text('Use amount'));
    await tester.pumpAndSettle();
    expect(amount(), '٥٠٫٠٠٧');
    await tester.tap(find.text('العربية'));
    await tester.pumpAndSettle();
    expect(amount(), '٥٠٫٠٠٧');
    await tester.enterText(field, '50.007');
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.text('راجع الميزانية'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('راجع الميزانية'));
    await tester.pumpAndSettle();
    expect(find.text('50.007 د.ك'), findsOneWidget);
  });
}
