import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:stamps_kitchen/planning/amount_input.dart';
import 'package:stamps_kitchen/planning/budget.dart';
import 'package:stamps_kitchen/planning/setup.dart';

void main() {
  test('Normalize a pasted amount without moving the selection', () {
    const value = TextEditingValue(
      text: '١2۳٫4٥０',
      selection: TextSelection.collapsed(offset: 2),
    );
    for (final ar in [true, false]) {
      final formatter = AmountInput(ar);
      final edited = formatter.formatEditUpdate(TextEditingValue.empty, value);
      expect(edited.text, ar ? '١٢٣٫٤٥٠' : '123.450');
      expect(edited.selection, value.selection);
      expect(parseKwd(edited.text), 123450);
      for (final bad in ['!', '@', '-30', '1,200', '1.2.3', '1.2345', '8a9']) {
        expect(
          formatter.formatEditUpdate(edited, TextEditingValue(text: bad)),
          edited,
        );
      }
    }
  });

  testWidgets(
    'Changing languages keeps the same fils and supports the keypad',
    (tester) async {
      await tester.pumpWidget(const MaterialApp(home: PlanningSetup()));
      final field = find.byType(TextField);
      String amount() => tester.widget<TextField>(field).controller!.text;
      await tester.enterText(field, '8٨۹.1٢۳');
      await tester.pumpAndSettle();
      expect(amount(), '٨٨٩٫١٢٣');
      await tester.tap(find.text('English'));
      await tester.pumpAndSettle();
      expect(amount(), '889.123');
      await tester.enterText(field, '٥٠٫۰۰۶');
      await tester.pumpAndSettle();
      expect(amount(), '50.006');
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
      expect(amount(), '50.007');
      await tester.tap(find.text('العربية'));
      await tester.pumpAndSettle();
      expect(amount(), '٥٠٫٠٠٧');
    },
  );
}
