// Convert typed Kuwaiti dinars without floating-point rounding.
int? parseKwd(String input) {
  final normalized = input
      .trim()
      .replaceAll('٫', '.')
      .replaceAllMapped(
        RegExp('[٠-٩۰-۹]'),
        (match) => (match[0]!.codeUnitAt(0) & 15).toString(),
      );
  if (!RegExp(r'^[0-9]+(?:\.[0-9]{1,3})?$').hasMatch(normalized)) {
    return null;
  }
  final parts = normalized.split('.');
  final fraction = parts.length == 1 ? '000' : parts.last.padRight(3, '0');
  final fils = int.tryParse(parts.first + fraction);
  if (fils == null || fils < 0 || fils > 9007199254740991) {
    return null;
  }
  return fils;
}

String formatKwd(int fils) =>
    '${fils ~/ 1000}.${(fils % 1000).toString().padLeft(3, '0')}';

class BudgetDraft {
  const BudgetDraft(this.fils, this.days, this.people);
  final int fils;
  final int days;
  final int people;

  // Keep unallocated fils visible instead of rounding above the total.
  int get dailyFils => fils ~/ days;
  int get remainder => fils % days;
}
