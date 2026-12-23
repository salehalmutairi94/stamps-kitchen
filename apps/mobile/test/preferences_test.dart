import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:stamps_kitchen/planning/foods.dart';
import 'package:stamps_kitchen/planning/preferences.dart';

void main() {
  test('Unique foods and familiar Arabic search terms', () {
    expect(foodOptions.map((f) => f.en).toSet().length, foodOptions.length);
    expect(foodOptions.map((f) => f.group).toSet().length, 10);
    expect(searchKey('عيش'), searchKey('أرز'));
    expect(searchKey('طماطم'), searchKey('طماط'));
  });

  testWidgets('Choose, change, confirm and cancel across languages', (
    tester,
  ) async {
    var saved = <String, FoodChoice>{};
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => Scaffold(
            body: ElevatedButton(
              onPressed: () async {
                final result = await Navigator.of(context)
                    .push<PreferenceResult>(
                      MaterialPageRoute<PreferenceResult>(
                        builder: (_) =>
                            IngredientPreferences(arabic: true, initial: saved),
                      ),
                    );
                if (result != null) {
                  saved = result.choices;
                }
              },
              child: const Text('Open'),
            ),
          ),
        ),
      ),
    );
    Future<void> press(Finder finder) async {
      await tester.ensureVisible(finder);
      await tester.pumpAndSettle();
      await tester.tap(finder);
      await tester.pumpAndSettle();
    }

    await press(find.text('Open'));
    await tester.enterText(find.byType(TextField), 'EGGS');
    await tester.pumpAndSettle();
    expect(find.text('بيض'), findsOneWidget);
    await press(find.byKey(const ValueKey('Eggs-prefer')));
    await press(find.text('English'));
    expect(find.text('Eggs'), findsOneWidget);
    await press(find.byKey(const ValueKey('Eggs-avoid')));
    expect(
      tester
          .widget<FilterChip>(find.byKey(const ValueKey('Eggs-prefer')))
          .selected,
      isFalse,
    );
    await press(find.text('Confirm choices (1)'));
    expect(saved, {'Eggs': FoodChoice.avoid});
    await press(find.text('Open'));
    await tester.enterText(find.byType(TextField), 'بيض');
    await tester.pumpAndSettle();
    await press(find.byKey(const ValueKey('Eggs-avoid')));
    await press(find.byType(BackButton));
    expect(saved, {'Eggs': FoodChoice.avoid});
  });
}
