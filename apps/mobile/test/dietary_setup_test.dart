import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:stamps_kitchen/planning/declarations.dart';
import 'package:stamps_kitchen/planning/dietary_setup.dart';

void main() {
  test('No defaults, unknown retains known entries, other needs text', () {
    final p = PersonDiet();
    expect(p.answered, isFalse);
    p.allergies.toggle('milk');
    p.allergies.toggle('unknown');
    p.restrictions.toggle('other');
    p.restrictions.note = '   ';
    expect(p.answered, isFalse);
    p.restrictions.note = 'Example';
    expect(p.answered, isTrue);
    expect(p.needsReview, isTrue);
    expect(p.allergies.items, contains('milk'));
    final copy = p.copy();
    copy.allergies.toggle('none');
    copy.restrictions.toggle('none');
    expect(copy.allergies.items, {'none'});
    expect(copy.restrictions.note, isEmpty);
    expect(copy.needsReview, isFalse);
    expect(p.allergies.items, contains('unknown'));
    expect(p.restrictions.note, 'Example');
    copy.allergies.toggle('egg');
    expect(copy.allergies.items, {'egg'});
  });

  test('Rename and removal cannot carry answers to a new slot', () {
    final a = PersonDiet();
    a.allergies.toggle('egg');
    final b = PersonDiet();
    b.allergies.toggle('milk');
    final changed = reconcileDiets(['A', 'B'], ['A', 'C'], [a, b]);
    expect(changed.first.allergies.items, {'egg'});
    expect(changed.last.answered, isFalse);
    expect(changed.last.allergies.items, isEmpty);
    final fewer = reconcileDiets(['A', 'B'], ['A'], [a, b]);
    expect(fewer.length, 1);
    expect(
      reconcileDiets(['A'], ['A', 'B'], fewer).last.allergies.items,
      isEmpty,
    );
  });

  testWidgets('Independent answers, bilingual editing and cancellation', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(420, 1100);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    var saved = <PersonDiet>[];
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) => Scaffold(
            body: ElevatedButton(
              onPressed: () async {
                final result = await Navigator.of(context).push<DietaryResult>(
                  MaterialPageRoute<DietaryResult>(
                    builder: (_) => DietarySetup(
                      arabic: true,
                      names: const ['A', 'B'],
                      initial: saved,
                    ),
                  ),
                );
                if (result != null) {
                  saved = result.people;
                }
              },
              child: const Text('Open'),
            ),
          ),
        ),
      ),
    );
    Finder key(String id) => find.byKey(ValueKey(id));
    Future<void> press(Finder f) async {
      await tester.ensureVisible(f);
      await tester.pumpAndSettle();
      await tester.tap(f);
      await tester.pumpAndSettle();
    }

    await press(find.text('Open'));
    expect(tester.widget<FilledButton>(key('diet-next')).onPressed, isNull);
    await press(key('allergy-egg'));
    await press(find.text('English'));
    expect(tester.widget<FilterChip>(key('allergy-egg')).selected, isTrue);
    await press(key('diet-none'));
    await press(key('diet-next'));
    expect(find.text('Person 2 of 2'), findsOneWidget);
    expect(tester.widget<FilterChip>(key('allergy-egg')).selected, isFalse);
    await press(key('allergy-unknown'));
    await press(key('diet-vegan'));
    await press(key('previous-person'));
    expect(tester.widget<FilterChip>(key('allergy-egg')).selected, isTrue);
    await press(key('diet-next'));
    await press(key('diet-next'));
    expect(saved.length, 2);
    expect(saved.first.allergies.items, {'egg'});
    expect(saved.last.needsReview, isTrue);
    await press(find.text('Open'));
    await press(key('allergy-none'));
    await press(find.byType(BackButton));
    expect(saved.first.allergies.items, {'egg'});
  });
}
