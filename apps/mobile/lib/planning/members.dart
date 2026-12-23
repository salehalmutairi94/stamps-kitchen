import 'package:material_ui/material_ui.dart';

import 'amount_input.dart';

class HouseholdMembers extends StatefulWidget {
  const HouseholdMembers({
    super.key,
    required this.arabic,
    required this.names,
  });
  final bool arabic;
  final List<String> names;

  @override
  State<HouseholdMembers> createState() => _HouseholdMembersState();
}

class _HouseholdMembersState extends State<HouseholdMembers> {
  late final List<TextEditingController> _names;
  late bool _arabic;
  String t(String ar, String en) => _arabic ? ar : en;

  @override
  void initState() {
    super.initState();
    _arabic = widget.arabic;
    // Work on a copy so the back button can cancel edits.
    _names = [
      for (final name in widget.names) TextEditingController(text: name),
    ];
  }

  @override
  void dispose() {
    for (final field in _names) {
      field.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    const forest = Color(0xFF234B37);
    return Directionality(
      textDirection: _arabic ? TextDirection.rtl : TextDirection.ltr,
      child: Scaffold(
        backgroundColor: const Color(0xFFF3F0E7),
        appBar: AppBar(
          backgroundColor: const Color(0xFFF3F0E7),
          foregroundColor: forest,
          leading: BackButton(onPressed: () => Navigator.pop(context)),
          actions: [
            TextButton(
              onPressed: () => setState(() => _arabic = !_arabic),
              child: Text(t('English', 'العربية')),
            ),
          ],
        ),
        body: SafeArea(
          child: ListView(
            padding: const EdgeInsets.fromLTRB(22, 8, 22, 32),
            children: [
              Text(
                t('أفراد البيت', 'Household members'),
                style: const TextStyle(
                  fontSize: 28,
                  fontWeight: FontWeight.bold,
                  color: forest,
                ),
              ),
              const SizedBox(height: 10),
              Text(
                t(
                  'تقدر تضيف اسم أو لقب لكل شخص. الأسماء اختيارية وتبقى في هالمسودة بس.',
                  'Add a name or nickname for each person. Names are optional and stay in this session.',
                ),
              ),
              const SizedBox(height: 22),
              for (var i = 0; i < _names.length; i++)
                Padding(
                  padding: const EdgeInsets.only(bottom: 14),
                  child: TextField(
                    key: ValueKey('member-$i'),
                    controller: _names[i],
                    maxLength: 40,
                    textInputAction: i + 1 == _names.length
                        ? TextInputAction.done
                        : TextInputAction.next,
                    decoration: InputDecoration(
                      labelText: t(
                        displayNumber('الشخص ${i + 1}', true),
                        'Person ${i + 1}',
                      ),
                      filled: true,
                      fillColor: Colors.white,
                      border: OutlineInputBorder(
                        borderRadius: BorderRadius.circular(16),
                      ),
                    ),
                  ),
                ),
              FilledButton(
                style: FilledButton.styleFrom(
                  backgroundColor: forest,
                  minimumSize: const Size(0, 54),
                ),
                onPressed: () => Navigator.pop(context, (
                  arabic: _arabic,
                  names: [for (final field in _names) field.text.trim()],
                )),
                child: Text(t('اعتماد الأسماء', 'Confirm members')),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
