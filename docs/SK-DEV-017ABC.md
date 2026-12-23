# Household budget setup

From the Flutter app directory run `flutter run -t lib/planning_preview.dart`. The existing main entry point stays unchanged. PlanningSetup opens in Arabic with an English switch. The preview uses system fonts and the project palette.

Enter the whole household budget in KWD with up to three decimal places. Examples include 120.500 and ١٢٠٫٥٠٠. Grouping separators and scientific notation are rejected. Zero supports planning from pantry stock. Days range from 1 to 30 and people from 1 to 20. Initial values of seven days and four people are editable.

Review divides the total by days using integer fils. It shows the remainder separately. These amounts are illustrative. The single shared budget covers groceries and supplies. The daily figure is not a price quote or a nutritional portion.

The draft exists only in memory. Future planner integration must resolve each person to a distinct authorized diner ID, collect preferences, allergies and equipment, and validate the complete request before sending it. The preview makes no network requests or database changes.

## Recovery installer

The installer checks main before locating Flutter. A tracked app retains its existing entry point. When no app is found and apps/mobile is absent or empty, the installer creates an iOS and Android Flutter project there. Only the new project's sample entry point and counter test are replaced. The organization com.stampskitchen is a development placeholder. Verify signing and app identifiers before publishing. Inspect the staged paths before typing PUSH.
