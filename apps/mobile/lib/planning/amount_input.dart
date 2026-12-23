import 'package:flutter/services.dart' as services;
import 'package:material_ui/material_ui.dart';

import 'budget.dart';

// All substitutions are one UTF-16 code unit wide, preserving caret offsets.
String displayNumber(String text, bool arabic) {
  final digits = arabic ? '٠١٢٣٤٥٦٧٨٩' : '0123456789';
  return text
      .replaceAllMapped(RegExp('[0-9٠-٩۰-۹０-９]'), (m) {
        return digits[m[0]!.codeUnitAt(0) & 15];
      })
      .replaceAll(RegExp(r'[.٫．](?=[0-9٠-٩]|$)'), arabic ? '٫' : '.');
}

class AmountInput extends services.TextInputFormatter {
  const AmountInput();

  @override
  services.TextEditingValue formatEditUpdate(
    services.TextEditingValue oldValue,
    services.TextEditingValue newValue,
  ) {
    if (!newValue.composing.isCollapsed) {
      return newValue;
    }
    final text = displayNumber(newValue.text, false);
    // Reject the entire edit, so a pasted negative or grouped amount cannot
    // silently become a different number.
    if (!RegExp(r'^[0-9٠-٩]*(?:[.٫][0-9٠-٩]{0,3})?$').hasMatch(text)) {
      return oldValue;
    }
    return newValue;
  }
}

// A separate entry path for hardware keyboards that produce punctuation.
Future<String?> enterAmount(BuildContext context, String initial, bool arabic) {
  var value = initial;
  // The custom keypad has no active system keyboard. Infer the last typed
  // digit style and let the user choose a different style for subsequent keys.
  final digits = RegExp('[0-9٠-٩۰-۹０-９]').allMatches(initial);
  var eastern =
      digits.isNotEmpty && RegExp('[٠-٩۰-۹]').hasMatch(digits.last[0]!);
  return showModalBottomSheet<String>(
    context: context,
    isScrollControlled: true,
    backgroundColor: const Color(0xFFF3F0E7),
    builder: (context) => StatefulBuilder(
      builder: (context, update) {
        void press(String key) {
          update(() {
            if (key == 'back') {
              if (value.isNotEmpty) {
                value = value.substring(0, value.length - 1);
              }
              return;
            }
            final entry = key == '.' && value.isEmpty ? '0.' : key;
            final next = value + displayNumber(entry, eastern);
            if (RegExp(r'^[0-9]+(?:\.[0-9]{0,3})?$')
                .hasMatch(displayNumber(next, false))) {
              value = next;
            }
          });
        }

        return Directionality(
          textDirection: TextDirection.ltr,
          child: SafeArea(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(18),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Row(
                    children: [
                      TextButton(
                        onPressed: () => update(() {
                          value = '';
                        }),
                        child: Text(arabic ? 'مسح' : 'Clear'),
                      ),
                      Expanded(
                        child: Text(
                          value.isEmpty ? displayNumber('0', eastern) : value,
                          textAlign: TextAlign.end,
                          style: const TextStyle(fontSize: 26),
                        ),
                      ),
                      IconButton(
                        onPressed: () => Navigator.pop(context),
                        tooltip: arabic ? 'إلغاء' : 'Cancel',
                        icon: const Icon(Icons.close),
                      ),
                    ],
                  ),
                  TextButton(
                    key: const ValueKey('digit-style'),
                    onPressed: () => update(() {
                      eastern = !eastern;
                    }),
                    child: Text(eastern ? '123' : '١٢٣'),
                  ),
                  for (final row in const [
                    ['1', '2', '3'],
                    ['4', '5', '6'],
                    ['7', '8', '9'],
                    ['.', '0', 'back'],
                  ])
                    Row(
                      children: [
                        for (final key in row)
                          Expanded(
                            child: Padding(
                              padding: const EdgeInsets.all(4),
                              child: OutlinedButton(
                                key: ValueKey('amount-$key'),
                                style: OutlinedButton.styleFrom(
                                  minimumSize: const Size(0, 48),
                                ),
                                onPressed: () => press(key),
                                child: key == 'back'
                                    ? Icon(
                                        Icons.backspace_outlined,
                                        semanticLabel: arabic
                                            ? 'حذف'
                                            : 'Delete',
                                      )
                                    : Text(
                                        displayNumber(key, eastern),
                                        style: const TextStyle(fontSize: 21),
                                      ),
                              ),
                            ),
                          ),
                      ],
                    ),
                  const SizedBox(height: 8),
                  FilledButton(
                    style: FilledButton.styleFrom(
                      minimumSize: const Size(double.infinity, 50),
                      backgroundColor: const Color(0xFF234B37),
                    ),
                    onPressed: parseKwd(displayNumber(value, false)) == null
                        ? null
                        : () => Navigator.pop(context, value),
                    child: Text(arabic ? 'اعتماد المبلغ' : 'Use amount'),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    ),
  );
}
