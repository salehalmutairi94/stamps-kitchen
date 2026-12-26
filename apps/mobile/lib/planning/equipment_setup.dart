import 'package:material_ui/material_ui.dart';

import 'equipment.dart';

class EquipmentSetup extends StatefulWidget {
  const EquipmentSetup({
    super.key,
    required this.initial,
    required this.arabic,
  });
  final Set<String> initial;
  final bool arabic;

  @override
  State<EquipmentSetup> createState() => _EquipmentSetupState();
}

class _EquipmentSetupState extends State<EquipmentSetup> {
  static const green = Color(0xFF234B37);
  static const cream = Color(0xFFF3F0E7);
  late final Set<String> _selected = widget.initial.toSet();
  late bool _ar = widget.arabic;
  String t(String ar, String en) => _ar ? ar : en;

  Widget _group(String title, List<String> ids) {
    return Card(
      color: Colors.white,
      elevation: 0,
      margin: const EdgeInsets.only(bottom: 12),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              title,
              style: const TextStyle(
                color: green,
                fontSize: 19,
                fontWeight: FontWeight.bold,
              ),
            ),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              runSpacing: 4,
              children: [
                for (final id in ids)
                  FilterChip(
                    key: ValueKey('device-$id'),
                    selected: _selected.contains(id),
                    selectedColor: const Color(0xFFDCE8D9),
                    label: Text(
                      t(kitchenDevices[id]!.ar, kitchenDevices[id]!.en),
                    ),
                    onSelected: (value) => setState(() {
                      if (value) {
                        _selected.add(id);
                      } else {
                        _selected.remove(id);
                      }
                    }),
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Directionality(
      textDirection: _ar ? TextDirection.rtl : TextDirection.ltr,
      child: Scaffold(
        backgroundColor: cream,
        appBar: AppBar(
          backgroundColor: cream,
          foregroundColor: green,
          leading: const BackButton(),
          actions: [
            TextButton(
              onPressed: () => setState(() => _ar = !_ar),
              child: Text(t('English', 'العربية')),
            ),
          ],
        ),
        body: SafeArea(
          child: Column(
            children: [
              Expanded(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.all(16),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Text(
                        t('أجهزة المطبخ', 'Kitchen equipment'),
                        style: const TextStyle(
                          color: green,
                          fontSize: 26,
                          fontWeight: FontWeight.bold,
                        ),
                      ),
                      const SizedBox(height: 8),
                      Text(
                        t(
                          'اختر الأجهزة المتوفرة في البيت لحصر الوصفات بها. إذا تركت القائمة فارغة، يمكن استخدام أي جهاز مدعوم.',
                          'Select the appliances you have to limit recipes to those devices. Leave the list empty to allow any supported equipment.',
                        ),
                      ),
                      const SizedBox(height: 16),
                      _group(t('الطبخ والتسخين', 'Cooking and heating'), const [
                        'stove',
                        'oven',
                        'microwave',
                        'air_fryer',
                        'grill',
                        'pressure_cooker',
                        'rice_cooker',
                        'steamer',
                      ]),
                      _group(t('التحضير', 'Preparation'), const [
                        'blender',
                        'food_processor',
                      ]),
                      TextButton(
                        key: const ValueKey('clear-equipment'),
                        onPressed: _selected.isEmpty
                            ? null
                            : () => setState(_selected.clear),
                        child: Text(t('مسح الاختيارات', 'Clear selection')),
                      ),
                    ],
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.all(12),
                child: SizedBox(
                  width: double.infinity,
                  child: FilledButton(
                    key: const ValueKey('save-equipment'),
                    style: FilledButton.styleFrom(
                      backgroundColor: green,
                      minimumSize: const Size(0, 54),
                    ),
                    onPressed: () => Navigator.pop<EquipmentResult>(context, (
                      arabic: _ar,
                      devices: Set<String>.unmodifiable(_selected),
                    )),
                    child: Text(
                      _selected.isEmpty
                          ? t('متابعة بدون قيود', 'Continue without limits')
                          : t(
                              'حفظ الأجهزة في المسودة',
                              'Save equipment to draft',
                            ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
