import 'package:flutter_test/flutter_test.dart';
import 'package:stamps_kitchen/main.dart' as app;

void main() {
  testWidgets('Launch household setup', (tester) async {
    app.main();
    await tester.pumpAndSettle();
    expect(find.text('ميزانية البيت'), findsOneWidget);
  });
}
