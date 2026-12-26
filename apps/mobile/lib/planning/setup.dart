import 'package:material_ui/material_ui.dart';

import 'amount_input.dart';
import 'budget.dart';
import 'foods.dart';
import 'preferences.dart';
import 'declarations.dart';
import 'dietary_setup.dart';
import 'equipment.dart';
import 'equipment_setup.dart';
import 'members.dart';

const _forest = Color(0xFF234B37);
const _cream = Color(0xFFF3F0E7);
const _sage = Color(0xFFDCE8D9);

class PlanningSetup extends StatefulWidget {
  const PlanningSetup({super.key});

  @override
  State<PlanningSetup> createState() => _PlanningSetupState();
}

class _PlanningSetupState extends State<PlanningSetup> {
  final _amount = TextEditingController();
  bool _arabic = true;
  int _days = 7;
  int _people = 4;
  bool _invalid = false;
  BudgetDraft? _review;
  final _names = List<String>.filled(20, '');
  bool _confirmed = false;

  void _language(bool arabic) {
    _arabic = arabic;
  }

  Future<void> _keypad() async {
    FocusScope.of(context).unfocus();
    final result = await enterAmount(context, _amount.text, _arabic);
    if (!mounted || result == null) {
      return;
    }
    _amount.value = TextEditingValue(
      text: result,
      selection: TextSelection.collapsed(offset: result.length),
    );
    setState(() => _invalid = false);
  }

  Map<String, FoodChoice> _preferences = {};
  bool _reviewedFoods = false;

  Future<void> _openPreferences() async {
    final result = await Navigator.of(context).push<PreferenceResult>(
      MaterialPageRoute<PreferenceResult>(
        builder: (_) =>
            IngredientPreferences(arabic: _arabic, initial: _preferences),
      ),
    );
    if (!mounted || result == null) {
      return;
    }
    setState(() {
      _language(result.arabic);
      _preferences = result.choices;
      _reviewedFoods = true;
    });
  }

  Widget _foodSummary(FoodChoice choice) {
    final names = foodOptions
        .where((f) => _preferences[f.en] == choice)
        .map((f) => t(f.ar, f.en))
        .toList();
    if (names.isEmpty) {
      return const SizedBox.shrink();
    }
    final label = choice == FoodChoice.prefer
        ? t('نفضّل', 'Prefer')
        : t('نتجنّب', 'Avoid');
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: Text('$label • ${names.join(t('، ', ', '))}'),
    );
  }

  List<PersonDiet> _diets = [];
  Future<void> _openDiets() async {
    final result = await Navigator.of(context).push<DietaryResult>(
      MaterialPageRoute<DietaryResult>(
        builder: (_) => DietarySetup(
          arabic: _arabic,
          names: _names.take(_people).toList(),
          initial: _diets,
        ),
      ),
    );
    if (!mounted || result == null) {
      return;
    }
    setState(() {
      _language(result.arabic);
      _diets = result.people;
    });
  }

  Set<String>? _equipment;
  Future<void> _openEquipment() async {
    final result = await Navigator.of(context).push<EquipmentResult>(
      MaterialPageRoute<EquipmentResult>(
        builder: (_) => EquipmentSetup(
          arabic: _arabic,
          initial: _equipment ?? const <String>{},
        ),
      ),
    );
    if (!mounted || result == null) {
      return;
    }
    setState(() {
      _language(result.arabic);
      _equipment = result.devices;
    });
  }

  Future<void> _openMembers() async {
    final result = await Navigator.of(context)
        .push<({bool arabic, List<String> names})>(
          MaterialPageRoute(
            builder: (_) => HouseholdMembers(
              arabic: _arabic,
              names: _names.take(_people).toList(),
            ),
          ),
        );
    if (!mounted || result == null) {
      return;
    }
    setState(() {
      _diets = reconcileDiets(_names, result.names, _diets);
      _names.setAll(0, result.names);
      _language(result.arabic);
      _confirmed = true;
    });
  }

  String t(String ar, String en) => _arabic ? ar : en;

  @override
  void dispose() {
    _amount.dispose();
    super.dispose();
  }

  void _submit() {
    FocusScope.of(context).unfocus();
    final fils = parseKwd(displayNumber(_amount.text, false));
    setState(() {
      _invalid = fils == null;
      if (fils != null) {
        _review = BudgetDraft(fils, _days, _people);
      }
    });
  }

  Widget _counter(String title, int value, int max, ValueChanged<int> update) =>
      Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Row(
          children: [
            Expanded(child: Text(title, style: const TextStyle(fontSize: 17))),
            IconButton(
              tooltip: t('تقليل $title', 'Decrease $title'),
              onPressed: value > 1 ? () => update(value - 1) : null,
              icon: const Icon(Icons.remove_circle_outline),
            ),
            Text(
              displayNumber('$value', _arabic),
              style: const TextStyle(fontWeight: FontWeight.bold, fontSize: 20),
            ),
            IconButton(
              tooltip: t('زيادة $title', 'Increase $title'),
              onPressed: value < max ? () => update(value + 1) : null,
              icon: const Icon(Icons.add_circle_outline),
            ),
          ],
        ),
      );

  Widget _detail(String label, String value, {bool typed = false}) => Padding(
    padding: const EdgeInsets.symmetric(vertical: 8),
    child: Wrap(
      alignment: WrapAlignment.spaceBetween,
      spacing: 12,
      children: [
        Text(label),
        Text(
          typed ? value : displayNumber(value, _arabic),
          textDirection: TextDirection.ltr,
          style: const TextStyle(fontWeight: FontWeight.bold),
        ),
      ],
    ),
  );

  @override
  Widget build(BuildContext context) {
    final draft = _review;
    final currency = t('د.ك', 'KWD');
    return Directionality(
      textDirection: _arabic ? TextDirection.rtl : TextDirection.ltr,
      child: Scaffold(
        backgroundColor: _cream,
        body: SafeArea(
          child: ListView(
            padding: const EdgeInsets.all(22),
            children: [
              Row(
                children: [
                  const CircleAvatar(
                    backgroundColor: _forest,
                    child: Text(
                      'SK',
                      style: TextStyle(color: Color(0xFFD5B274)),
                    ),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Text(
                      t('ستامبس كيتشن', 'Stamps Kitchen'),
                      style: const TextStyle(
                        fontWeight: FontWeight.bold,
                        color: _forest,
                      ),
                    ),
                  ),
                  TextButton(
                    onPressed: () => setState(() => _language(!_arabic)),
                    child: Text(t('English', 'العربية')),
                  ),
                ],
              ),
              const SizedBox(height: 32),
              Text(
                draft == null
                    ? t('ميزانية البيت', 'Household budget')
                    : t('مراجعة الميزانية', 'Budget review'),
                style: const TextStyle(
                  color: _forest,
                  fontSize: 30,
                  fontWeight: FontWeight.bold,
                ),
              ),
              const SizedBox(height: 10),
              Text(
                t(
                  'الميزانية تشمل الأكل ومستلزمات البيت.',
                  'Include food and household supplies in one budget.',
                ),
              ),
              const SizedBox(height: 24),
              DecoratedBox(
                decoration: BoxDecoration(
                  color: draft == null ? Colors.white : _sage,
                  borderRadius: BorderRadius.circular(22),
                ),
                child: Padding(
                  padding: const EdgeInsets.all(18),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: draft == null
                        ? [
                            TextField(
                              controller: _amount,
                              textDirection: TextDirection.ltr,
                              inputFormatters: [const AmountInput()],
                              autocorrect: false,
                              enableSuggestions: false,
                              textAlign: _arabic
                                  ? TextAlign.right
                                  : TextAlign.left,
                              keyboardType:
                                  const TextInputType.numberWithOptions(
                                    decimal: true,
                                  ),
                              onChanged: (_) {
                                if (_invalid) {
                                  setState(() => _invalid = false);
                                }
                              },
                              onSubmitted: (_) => _submit(),
                              decoration: InputDecoration(
                                labelText: t(
                                  'الميزانية الكلية (د.ك)',
                                  'Total budget (KWD)',
                                ),
                                hintText: displayNumber('120.500', _arabic),
                                suffixIcon: IconButton(
                                  key: const ValueKey('budget-keypad'),
                                  tooltip: t('لوحة الأرقام', 'Number pad'),
                                  onPressed: _keypad,
                                  icon: const Icon(Icons.dialpad),
                                ),
                                border: const OutlineInputBorder(),
                                errorMaxLines: 3,
                                errorText: _invalid
                                    ? t(
                                        'أدخل مبلغًا مثل ١٢٠٫٥٠٠',
                                        'Enter an amount such as 120.500',
                                      )
                                    : null,
                              ),
                            ),
                            const SizedBox(height: 12),
                            _counter(
                              t('عدد الأيام', 'Days'),
                              _days,
                              30,
                              (v) => setState(() => _days = v),
                            ),
                            const Divider(),
                            _counter(
                              t('عدد الأشخاص', 'People'),
                              _people,
                              20,
                              (v) => setState(() {
                                _people = v;
                                _confirmed = false;
                              }),
                            ),
                          ]
                        : [
                            Text(
                              t(
                                'ميزانية البيت اليومية',
                                'Daily household budget',
                              ),
                              style: const TextStyle(
                                fontSize: 17,
                                color: _forest,
                              ),
                            ),
                            const SizedBox(height: 4),
                            Align(
                              alignment: AlignmentDirectional.centerStart,
                              child: Text(
                                displayNumber(
                                  '${formatKwd(draft.dailyFils)} $currency',
                                  _arabic,
                                ),
                                textDirection: TextDirection.ltr,
                                style: const TextStyle(
                                  fontSize: 28,
                                  fontWeight: FontWeight.bold,
                                  color: _forest,
                                ),
                              ),
                            ),
                            const Divider(height: 28),
                            _detail(
                              t('الإجمالي', 'Total'),
                              '${_amount.text} $currency',
                              typed: true,
                            ),
                            _detail(t('عدد الأيام', 'Days'), '${draft.days}'),
                            _detail(
                              t('عدد الأشخاص', 'People'),
                              '${draft.people}',
                            ),
                            if (draft.remainder > 0)
                              _detail(
                                t('المتبقي بعد التقسيم', 'Unallocated'),
                                '${formatKwd(draft.remainder)} $currency',
                              ),
                            const SizedBox(height: 8),
                            Text(
                              t(
                                'هذا تقسيم مبدئي قبل حساب أسعار المنتجات.',
                                'Product prices haven’t been calculated yet.',
                              ),
                            ),
                          ],
                  ),
                ),
              ),
              const SizedBox(height: 20),
              if (draft != null && _confirmed) ...[
                Text(
                  t('أفراد البيت', 'Household members'),
                  style: const TextStyle(fontWeight: FontWeight.bold),
                ),
                const SizedBox(height: 8),
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    for (var i = 0; i < draft.people; i++)
                      Chip(
                        label: Text(
                          _names[i].isEmpty
                              ? t(
                                  displayNumber('الشخص ${i + 1}', true),
                                  'Person ${i + 1}',
                                )
                              : _names[i],
                        ),
                      ),
                  ],
                ),
                const SizedBox(height: 16),
              ],
              FilledButton(
                style: FilledButton.styleFrom(
                  backgroundColor: _forest,
                  minimumSize: const Size(0, 54),
                ),
                onPressed: draft == null ? _submit : _openMembers,
                child: Text(
                  draft == null
                      ? t('راجع الميزانية', 'Review budget')
                      : _confirmed
                      ? t('تعديل الأسماء', 'Edit members')
                      : t('إضافة أفراد البيت', 'Continue to members'),
                ),
              ),
              if (draft != null && _confirmed) ...[
                const SizedBox(height: 16),
                if (_reviewedFoods) ...[
                  _foodSummary(FoodChoice.prefer),
                  _foodSummary(FoodChoice.avoid),
                  if (_preferences.isEmpty)
                    Text(t('بدون تفضيلات', 'No preferences')),
                ],
                FilledButton(
                  key: const ValueKey('open-foods'),
                  style: FilledButton.styleFrom(
                    backgroundColor: _forest,
                    minimumSize: const Size(0, 54),
                  ),
                  onPressed: _openPreferences,
                  child: Text(
                    _reviewedFoods
                        ? t('تعديل المكونات', 'Edit ingredients')
                        : t('اختيار المكونات', 'Choose ingredients'),
                  ),
                ),
                const SizedBox(height: 8),
              ],
              if (draft != null && _confirmed && _reviewedFoods) ...[
                if (_diets.isNotEmpty)
                  Text(
                    _diets.any((p) => p.needsReview)
                        ? t(
                            'توجد تفاصيل تحتاج إلى مراجعة',
                            'Some details need review',
                          )
                        : t(
                            'تم تسجيل الإجابات في المسودة',
                            'Answers recorded in this draft',
                          ),
                  ),
                const SizedBox(height: 8),
                FilledButton(
                  key: const ValueKey('open-diets'),
                  style: FilledButton.styleFrom(
                    backgroundColor: _forest,
                    minimumSize: const Size(0, 54),
                  ),
                  onPressed: _openDiets,
                  child: Text(
                    t(
                      'الحساسية والقيود الغذائية',
                      'Allergies and dietary restrictions',
                    ),
                  ),
                ),
                const SizedBox(height: 8),
              ],
              if (draft != null &&
                  _confirmed &&
                  _reviewedFoods &&
                  _diets.length == _people &&
                  _diets.every((p) => p.answered)) ...[
                if (_equipment != null)
                  Padding(
                    padding: const EdgeInsets.symmetric(vertical: 10),
                    child: Text(
                      equipmentSummary(_equipment!, _arabic),
                      key: const ValueKey('equipment-summary'),
                    ),
                  ),
                FilledButton(
                  key: const ValueKey('open-equipment'),
                  style: FilledButton.styleFrom(
                    backgroundColor: _forest,
                    minimumSize: const Size(0, 54),
                  ),
                  onPressed: _openEquipment,
                  child: Text(
                    _equipment == null
                        ? t('اختيار أجهزة المطبخ', 'Choose kitchen equipment')
                        : t('تعديل أجهزة المطبخ', 'Edit kitchen equipment'),
                  ),
                ),
                const SizedBox(height: 8),
              ],
              if (draft != null)
                TextButton(
                  onPressed: () => setState(() => _review = null),
                  child: Text(
                    t('تعديل الميزانية', 'Edit'),
                    style: const TextStyle(color: _forest),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}
