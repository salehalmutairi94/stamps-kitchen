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
  const AmountInput(this.arabic);
  final bool arabic;

  @override
  services.TextEditingValue formatEditUpdate(
    services.TextEditingValue oldValue,
    services.TextEditingValue newValue,
  ) {
    if (!newValue.composing.isCollapsed) {
      return newValue;
    }
    final text = displayNumber(newValue.text, arabic);
    // Reject the entire edit, so a pasted negative or grouped amount cannot
    // silently become a different number.
    if (!RegExp(r'^[0-9٠-٩]*(?:[.٫][0-9٠-٩]{0,3})?$').hasMatch(text)) {
      return oldValue;
    }
    return newValue.copyWith(text: text);
  }
}

// A separate entry path for hardware keyboards that produce punctuation.
Future<String?> enterAmount(BuildContext context, String initial, bool arabic) {
  var value = displayNumber(initial, false);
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
            final next = key == '.' && value.isEmpty ? '0.' : value + key;
            if (RegExp(r'^[0-9]+(?:\.[0-9]{0,3})?$').hasMatch(next)) {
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
                          displayNumber(value.isEmpty ? '0' : value, arabic),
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
                                        displayNumber(key, arabic),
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
                    onPressed: parseKwd(value) == null
                        ? null
                        : () => Navigator.pop(
                            context,
                            displayNumber(value, arabic),
                          ),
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
