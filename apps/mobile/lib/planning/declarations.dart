// Local display options only. Backend identifiers require a reviewed mapping.
typedef LabelPair = ({String ar, String en});
const allergyOptions = <String, LabelPair>{
  'milk': (ar: 'حليب', en: 'Milk'),
  'egg': (ar: 'بيض', en: 'Eggs'),
  'peanut': (ar: 'فول سوداني', en: 'Peanuts'),
  'nuts': (ar: 'مكسرات شجرية', en: 'Tree nuts'),
  'wheat': (ar: 'قمح', en: 'Wheat'),
  'soy': (ar: 'صويا', en: 'Soy'),
  'sesame': (ar: 'سمسم', en: 'Sesame'),
  'fish': (ar: 'سمك', en: 'Fish'),
  'crustaceans': (ar: 'قشريات', en: 'Crustaceans'),
  'molluscs': (ar: 'رخويات', en: 'Molluscs'),
};
const dietOptions = <String, LabelPair>{
  'vegetarian': (ar: 'نباتي', en: 'Vegetarian'),
  'vegan': (ar: 'نباتي بالكامل', en: 'Vegan'),
  'gluten': (ar: 'بدون غلوتين', en: 'Gluten-free'),
  'lactose': (ar: 'بدون لاكتوز', en: 'Lactose-free'),
  'pork': (ar: 'بدون لحم خنزير', en: 'No pork'),
};

class Declaration {
  final Set<String> items = {};
  String note = '';
  bool get answered =>
      items.isNotEmpty && (!items.contains('other') || note.trim().isNotEmpty);
  bool get needsReview =>
      !answered || items.contains('unknown') || items.contains('other');

  void toggle(String id) {
    if (items.remove(id)) {
      if (id == 'other') {
        note = '';
      }
      return;
    }
    if (id == 'none') {
      items.clear();
      note = '';
    } else {
      items.remove('none');
    }
    items.add(id);
  }

  Declaration copy() {
    final result = Declaration();
    result.items.addAll(items);
    result.note = note;
    return result;
  }
}

class PersonDiet {
  PersonDiet() : allergies = Declaration(), restrictions = Declaration();
  PersonDiet._(this.allergies, this.restrictions);
  final Declaration allergies;
  final Declaration restrictions;
  bool get answered => allergies.answered && restrictions.answered;
  bool get needsReview => allergies.needsReview || restrictions.needsReview;
  PersonDiet copy() => PersonDiet._(allergies.copy(), restrictions.copy());
}

// An unnamed member has only a slot identity in this temporary draft.
List<PersonDiet> reconcileDiets(
  List<String> names,
  List<String> updated,
  List<PersonDiet> previous,
) {
  if (previous.isEmpty) {
    return [];
  }
  return List.generate(
    updated.length,
    (i) => i < previous.length && i < names.length && names[i] == updated[i]
        ? previous[i]
        : PersonDiet(),
  );
}
