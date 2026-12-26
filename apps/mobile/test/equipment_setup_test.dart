import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:stamps_kitchen/planning/equipment.dart';
import 'package:stamps_kitchen/planning/equipment_setup.dart';

void main() {
  test('Summary follows catalogue order in both languages', () {
    expect(equipmentSummary({'oven', 'stove'}, true), contains('موقد، فرن'));
    expect(
      equipmentSummary({'oven', 'stove'}, false),
      contains('Stovetop, Oven'),
    );
    expect(equipmentSummary({}, false), 'All supported equipment allowed');
  });

  testWidgets(
    'Confirm unrestricted, edit, switch languages, discard and clear',
    (tester) async {
      EquipmentResult? saved;
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Builder(
              builder: (context) => TextButton(
                onPressed: () async {
                  final result = await Navigator.of(context)
                      .push<EquipmentResult>(
                        MaterialPageRoute<EquipmentResult>(
                          builder: (_) => EquipmentSetup(
                            initial: saved?.devices ?? const <String>{},
                            arabic: saved?.arabic ?? true,
                          ),
                        ),
                      );
                  if (result != null) {
                    saved = result;
                  }
                },
                child: const Text('Open'),
              ),
            ),
          ),
        ),
      );
      Future<void> tap(Finder target) async {
        await tester.ensureVisible(target);
        await tester.pumpAndSettle();
        await tester.tap(target);
        await tester.pumpAndSettle();
      }

      Finder key(String id) => find.byKey(ValueKey(id));
      await tap(find.text('Open'));
      expect(saved, isNull);
      expect(find.text('متابعة بدون قيود'), findsOneWidget);
      await tap(key('save-equipment'));
      expect(saved!.devices, isEmpty);
      await tap(find.text('Open'));
      for (final id in kitchenDevices.keys) {
        expect(key('device-$id'), findsOneWidget);
      }
      await tap(key('device-oven'));
      await tap(find.text('English'));
      expect(tester.widget<FilterChip>(key('device-oven')).selected, isTrue);
      await tap(key('device-air_fryer'));
      await tap(key('save-equipment'));
      expect(saved!.arabic, isFalse);
      expect(saved!.devices, {'oven', 'air_fryer'});
      await tap(find.text('Open'));
      await tap(key('device-oven'));
      await tap(find.byType(BackButton));
      expect(saved!.devices, {'oven', 'air_fryer'});
      await tap(find.text('Open'));
      expect(tester.widget<FilterChip>(key('device-oven')).selected, isTrue);
      await tap(key('clear-equipment'));
      expect(find.text('Continue without limits'), findsOneWidget);
      await tap(key('save-equipment'));
      expect(saved!.devices, isEmpty);
    },
  );
}
