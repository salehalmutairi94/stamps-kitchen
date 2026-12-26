typedef EquipmentResult = ({bool arabic, Set<String> devices});

const kitchenDevices = <String, ({String ar, String en})>{
  'stove': (ar: 'موقد', en: 'Stovetop'),
  'oven': (ar: 'فرن', en: 'Oven'),
  'microwave': (ar: 'ميكروويف', en: 'Microwave'),
  'air_fryer': (ar: 'قلاية هوائية', en: 'Air fryer'),
  'grill': (ar: 'شواية', en: 'Grill'),
  'pressure_cooker': (ar: 'قدر ضغط', en: 'Pressure cooker'),
  'rice_cooker': (ar: 'طباخة أرز', en: 'Rice cooker'),
  'steamer': (ar: 'قدر بخار', en: 'Steamer'),
  'blender': (ar: 'خلاط', en: 'Blender'),
  'food_processor': (ar: 'محضّرة طعام', en: 'Food processor'),
};

String equipmentSummary(Set<String> devices, bool arabic) {
  if (devices.isEmpty) {
    return arabic
        ? 'لا قيود على أجهزة المطبخ'
        : 'All supported equipment allowed';
  }
  final names = kitchenDevices.entries
      .where((e) => devices.contains(e.key))
      .map((e) => arabic ? e.value.ar : e.value.en)
      .join(arabic ? '، ' : ', ');
  return arabic
      ? 'الأجهزة المتاحة فقط — $names'
      : 'Available equipment only — $names';
}
