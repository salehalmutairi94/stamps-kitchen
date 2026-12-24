import 'package:material_ui/material_ui.dart';

import 'amount_input.dart';
import 'declarations.dart';

typedef DietaryResult = ({bool arabic, List<PersonDiet> people});

class DietarySetup extends StatefulWidget {
  const DietarySetup({
    super.key,
    required this.names,
    required this.arabic,
    required this.initial,
  });
  final List<String> names;
  final bool arabic;
  final List<PersonDiet> initial;

  @override
  State<DietarySetup> createState() => _DietarySetupState();
}

class _DietarySetupState extends State<DietarySetup> {
  static const green = Color(0xFF234B37);
  late final List<PersonDiet> _people;
  late bool _ar;
  int _index = 0;
  String t(String ar, String en) => _ar ? ar : en;

  @override
  void initState() {
    super.initState();
    _ar = widget.arabic;
    _people = List.generate(
      widget.names.length,
      (i) =>
          i < widget.initial.length ? widget.initial[i].copy() : PersonDiet(),
    );
  }

  Widget _panel(bool allergy) {
    final answer = allergy
        ? _people[_index].allergies
        : _people[_index].restrictions;
    final group = allergy ? 'allergy' : 'diet';
    final labels = <String, LabelPair>{
      'none': (
        ar: allergy ? 'لا توجد حساسية معروفة' : 'لا توجد قيود',
        en: allergy ? 'No known allergies' : 'No restrictions',
      ),
      'unknown': (ar: 'غير متأكد', en: 'Not sure'),
      ...(allergy ? allergyOptions : dietOptions),
      'other': (ar: 'أخرى', en: 'Other'),
    };
    return Card(
      color: Colors.white,
      elevation: 0,
      margin: const EdgeInsets.only(bottom: 14),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              t(
                allergy ? 'الحساسية الغذائية' : 'القيود الغذائية',
                allergy ? 'Food allergies' : 'Dietary restrictions',
              ),
              style: const TextStyle(
                fontSize: 19,
                fontWeight: FontWeight.bold,
                color: green,
              ),
            ),
            const SizedBox(height: 10),
            Wrap(
              spacing: 7,
              runSpacing: 4,
              children: [
                for (final item in labels.entries)
                  FilterChip(
                    key: ValueKey('$group-${item.key}'),
                    selected: answer.items.contains(item.key),
                    selectedColor: item.key == 'unknown'
                        ? const Color(0xFFF8E9C9)
                        : const Color(0xFFDCE8D9),
                    label: Text(t(item.value.ar, item.value.en)),
                    onSelected: (_) => setState(() => answer.toggle(item.key)),
                  ),
              ],
            ),
            if (answer.items.contains('other')) ...[
              const SizedBox(height: 12),
              TextFormField(
                key: ValueKey('$group-note-$_index'),
                initialValue: answer.note,
                maxLength: 120,
                decoration: InputDecoration(
                  border: const OutlineInputBorder(),
                  labelText: t('أضف التفاصيل', 'Add details'),
                ),
                onChanged: (text) => setState(() => answer.note = text),
              ),
            ],
          ],
        ),
      ),
    );
  }

  void _step(int index) {
    FocusScope.of(context).unfocus();
    setState(() => _index = index);
  }

  @override
  Widget build(BuildContext context) {
    final person = _people[_index];
    final number = displayNumber('${_index + 1}', _ar);
    final count = displayNumber('${_people.length}', _ar);
    final last = _index == _people.length - 1;
    final enabled =
        person.answered && (!last || _people.every((p) => p.answered));
    final name = widget.names[_index];
    return Directionality(
      textDirection: _ar ? TextDirection.rtl : TextDirection.ltr,
      child: Scaffold(
        backgroundColor: const Color(0xFFF3F0E7),
        appBar: AppBar(
          backgroundColor: const Color(0xFFF3F0E7),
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
                child: ListView(
                  key: ValueKey(_index),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 18,
                    vertical: 8,
                  ),
                  children: [
                    Text(
                      t('الشخص $number من $count', 'Person $number of $count'),
                      style: const TextStyle(
                        color: green,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    if (name.isNotEmpty)
                      Text(
                        name,
                        style: const TextStyle(
                          fontSize: 25,
                          fontWeight: FontWeight.bold,
                          color: green,
                        ),
                      ),
                    const SizedBox(height: 10),
                    LinearProgressIndicator(
                      value: (_index + 1) / _people.length,
                      color: green,
                      backgroundColor: const Color(0xFFDCE8D9),
                    ),
                    const SizedBox(height: 12),
                    Text(
                      t(
                        'اختر إجابة لكل قسم. هذه مسودة مؤقتة ولا تتحقق من سلامة الوجبات.',
                        'Answer both sections. This temporary draft does not check meal safety.',
                      ),
                    ),
                    const SizedBox(height: 16),
                    _panel(true),
                    _panel(false),
                    if (person.answered && person.needsReview)
                      Text(
                        t('تحتاج التفاصيل إلى مراجعة.', 'Details need review.'),
                      ),
                  ],
                ),
              ),
              Padding(
                padding: const EdgeInsets.all(12),
                child: Row(
                  children: [
                    if (_index > 0)
                      TextButton(
                        key: const ValueKey('previous-person'),
                        onPressed: () => _step(_index - 1),
                        child: Text(t('السابق', 'Previous')),
                      ),
                    Expanded(
                      child: FilledButton(
                        key: const ValueKey('diet-next'),
                        style: FilledButton.styleFrom(
                          backgroundColor: green,
                          minimumSize: const Size(0, 52),
                        ),
                        onPressed: !enabled
                            ? null
                            : () {
                                if (!last) {
                                  _step(_index + 1);
                                  return;
                                }
                                Navigator.pop<DietaryResult>(context, (
                                  arabic: _ar,
                                  people: _people,
                                ));
                              },
                        child: Text(
                          last
                              ? t('حفظ في المسودة', 'Save to draft')
                              : t('الشخص التالي', 'Next person'),
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
