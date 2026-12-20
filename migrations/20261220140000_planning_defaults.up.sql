CREATE TABLE household.planning_defaults(
 household_id uuid PRIMARY KEY REFERENCES household.households(id),
 revision bigint NOT NULL CHECK(revision>0),
 days integer NOT NULL CHECK(days BETWEEN 1 AND 30),
 meals text[] NOT NULL CHECK(cardinality(meals) BETWEEN 1 AND 4 AND array_position(meals,NULL) IS NULL
 AND meals <@ ARRAY['BREAKFAST','LUNCH','DINNER','SNACK']),
 budget_fils bigint CHECK(budget_fils BETWEEN 0 AND 9007199254740991),
 shopping_strategy text NOT NULL CHECK(shopping_strategy IN ('CHEAPEST_BASKET','SINGLE_STORE','SELECTED_STORES')),
 equipment_mode text NOT NULL CHECK(equipment_mode IN ('AUTOMATIC','SELECTED_ONLY','NO_APPLIANCES'))
);
REVOKE ALL ON household.planning_defaults FROM PUBLIC;
