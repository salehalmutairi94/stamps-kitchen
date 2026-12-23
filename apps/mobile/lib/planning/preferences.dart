import 'package:material_ui/material_ui.dart';

import 'amount_input.dart';
import 'foods.dart';

enum FoodChoice { prefer, avoid }

typedef PreferenceResult = ({bool arabic, Map<String, FoodChoice> choices});

String searchKey(String value) => value
    .trim()
    .toLowerCase()
    .replaceAll(RegExp('[أإآ]'), 'ا')
    .replaceAll(RegExp('[ً-ْـ]'), '')
    .replaceAll('طماطم', 'طماط')
    .replaceAll('بطاطس', 'بطاط')
    .replaceAll('عيش', 'ارز')
    .replaceAll('زبادي', 'روب');

class IngredientPreferences extends StatefulWidget {
  const IngredientPreferences({
    super.key,
    required this.arabic,
    required this.initial,
  });
  final bool arabic;
  final Map<String, FoodChoice> initial;

  @override
  State<IngredientPreferences> createState() => _IngredientPreferencesState();
}

class _IngredientPreferencesState extends State<IngredientPreferences> {
  late bool _ar;
  late final Map<String, FoodChoice> _choices;
  final _search = TextEditingController();
  String? _group;
  bool _selected = false;

  @override
  void initState() {
    super.initState();
    _ar = widget.arabic;
    _choices = Map.of(widget.initial);
  }

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  String t(String ar, String en) => _ar ? ar : en;

  void _toggle(String key, FoodChoice choice) {
    setState(() {
      if (_choices[key] == choice) {
        _choices.remove(key);
      } else {
        _choices[key] = choice;
      }
    });
  }

  Widget _chip(FoodOption food, FoodChoice choice) {
    final prefer = choice == FoodChoice.prefer;
    final selected = _choices[food.en] == choice;
    return FilterChip(
      key: ValueKey('${food.en}-${choice.name}'),
      label: Text(prefer ? t('نفضّله', 'Prefer') : t('نتجنّبه', 'Avoid')),
      selected: selected,
      selectedColor: prefer ? const Color(0xFFDCE8D9) : const Color(0xFFF5DAD0),
      onSelected: (_) => _toggle(food.en, choice),
    );
  }

  @override
  Widget build(BuildContext context) {
    const green = Color(0xFF234B37);
    final query = searchKey(_search.text);
    final groups = {for (final f in foodOptions) f.group: f.groupAr};
    final results = foodOptions
        .where(
          (f) =>
              (!_selected || _choices.containsKey(f.en)) &&
              (_group == null || _group == f.group) &&
              (searchKey(f.en).contains(query) ||
                  searchKey(f.ar).contains(query)),
        )
        .toList();
    final count = displayNumber('${_choices.length}', _ar);
    return Directionality(
      textDirection: _ar ? TextDirection.rtl : TextDirection.ltr,
      child: Scaffold(
        backgroundColor: const Color(0xFFF3F0E7),
        appBar: AppBar(
          backgroundColor: const Color(0xFFF3F0E7),
          foregroundColor: green,
          leading: const BackButton(),
          title: Text(t('المكونات', 'Ingredients')),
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
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 6),
                child: TextField(
                  controller: _search,
                  onChanged: (_) => setState(() {}),
                  decoration: InputDecoration(
                    filled: true,
                    fillColor: Colors.white,
                    prefixIcon: const Icon(Icons.search),
                    hintText: t(
                      'ابحث بالعربي أو الإنجليزي',
                      'Search in English or Arabic',
                    ),
                    suffixIcon: _search.text.isEmpty
                        ? null
                        : IconButton(
                            icon: const Icon(Icons.close),
                            tooltip: t('مسح', 'Clear'),
                            onPressed: () => setState(_search.clear),
                          ),
                    border: OutlineInputBorder(
                      borderRadius: BorderRadius.circular(18),
                    ),
                  ),
                ),
              ),
              SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.symmetric(horizontal: 16),
                child: Row(
                  children: [
                    ChoiceChip(
                      label: Text(t('الكل', 'All')),
                      selected: !_selected && _group == null,
                      onSelected: (_) => setState(() {
                        _group = null;
                        _selected = false;
                      }),
                    ),
                    const SizedBox(width: 6),
                    ChoiceChip(
                      label: Text(t('اختياراتي ($count)', 'Selected ($count)')),
                      selected: _selected,
                      onSelected: (_) => setState(() {
                        _group = null;
                        _selected = !_selected;
                      }),
                    ),
                    for (final g in groups.entries)
                      Padding(
                        padding: const EdgeInsetsDirectional.only(start: 6),
                        child: ChoiceChip(
                          label: Text(t(g.value, g.key)),
                          selected: _group == g.key,
                          onSelected: (active) => setState(() {
                            _selected = false;
                            _group = active ? g.key : null;
                          }),
                        ),
                      ),
                  ],
                ),
              ),
              Expanded(
                child: ListView.builder(
                  key: ValueKey((_group, _selected, query)),
                  keyboardDismissBehavior:
                      ScrollViewKeyboardDismissBehavior.onDrag,
                  padding: const EdgeInsets.symmetric(
                    horizontal: 16,
                    vertical: 10,
                  ),
                  itemCount: results.length + 1,
                  itemBuilder: (context, index) {
                    if (index == 0) {
                      return Padding(
                        padding: const EdgeInsets.only(bottom: 10),
                        child: Text(
                          results.isEmpty
                              ? t(
                                  'ما في نتائج. جرّب تغيير البحث أو الفئة.',
                                  'No matches. Try another search or category.',
                                )
                              : t(
                                  'اختيارات البيت حسب الذوق فقط. الحساسية الغذائية لها خطوة منفصلة.',
                                  'Household taste preferences only. Allergies require a separate step.',
                                ),
                        ),
                      );
                    }
                    final f = results[index - 1];
                    return Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        if (index == 1 || results[index - 2].group != f.group)
                          Padding(
                            padding: const EdgeInsets.symmetric(vertical: 10),
                            child: Text(
                              t(f.groupAr, f.group),
                              style: const TextStyle(
                                color: green,
                                fontSize: 18,
                                fontWeight: FontWeight.bold,
                              ),
                            ),
                          ),
                        Card(
                          color: Colors.white,
                          elevation: 0,
                          margin: const EdgeInsets.only(bottom: 8),
                          child: Padding(
                            padding: const EdgeInsets.all(12),
                            child: Wrap(
                              spacing: 10,
                              runSpacing: 4,
                              alignment: WrapAlignment.spaceBetween,
                              crossAxisAlignment: WrapCrossAlignment.center,
                              children: [
                                Text(
                                  t(f.ar, f.en),
                                  style: const TextStyle(
                                    fontSize: 17,
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                                Wrap(
                                  spacing: 6,
                                  children: [
                                    _chip(f, FoodChoice.prefer),
                                    _chip(f, FoodChoice.avoid),
                                  ],
                                ),
                              ],
                            ),
                          ),
                        ),
                      ],
                    );
                  },
                ),
              ),
              Padding(
                padding: const EdgeInsets.all(12),
                child: FilledButton(
                  style: FilledButton.styleFrom(
                    backgroundColor: green,
                    minimumSize: const Size(double.infinity, 50),
                  ),
                  onPressed: () => Navigator.pop<PreferenceResult>(context, (
                    arabic: _ar,
                    choices: Map<String, FoodChoice>.of(_choices),
                  )),
                  child: Text(
                    t('اعتماد الاختيارات ($count)', 'Confirm choices ($count)'),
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
