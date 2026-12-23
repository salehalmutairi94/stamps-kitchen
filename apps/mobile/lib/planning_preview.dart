import 'package:material_ui/material_ui.dart';

import 'planning/setup.dart';

void main() {
  runApp(
    MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: ThemeData(colorSchemeSeed: const Color(0xFF234B37)),
      home: const PlanningSetup(),
    ),
  );
}
