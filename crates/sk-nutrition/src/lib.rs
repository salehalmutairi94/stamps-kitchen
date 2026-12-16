//! Pure nutrition arithmetic for normalized edible mass and per-100-g profiles.
//! The repository must validate ingredient identity, source eligibility, state,
//! canonical nutrient units, and measurement basis before calling this kernel.

// Six decimal places, matching the existing measurement boundary.
pub const SCALE: i128 = 1_000_000;
// Maximum scaled value representable by PostgreSQL NUMERIC(18,6).
const MAX_MICROS: i128 = 999_999_999_999_999_999;
// Bounds request work and rejects unexpectedly large ingredient arrays.
const MAX_INGREDIENTS: usize = 256;
pub const CALCULATION_VERSION: &str = "nutrition-edible-100g-v1";

// Each line represents ONE ingredient's contribution to ONE canonical nutrient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contribution {
    // Edible grams, multiplied by SCALE; never as-purchased weight.
    pub edible_grams_micros: i128,
    // Canonical nutrient units per 100 edible grams, multiplied by SCALE.
    // None means missing data, not a measured zero.
    pub per_100g_micros: Option<i128>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    Complete,
    Partial,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NutrientResult {
    // Known subtotal, or None when no ingredient has a known value.
    pub total_micros: Option<i128>,
    // Known subtotal divided by equal recipe servings.
    pub per_serving_micros: Option<i128>,
    pub coverage: Coverage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NutritionError {
    InvalidQuantity,
    InvalidNutrient,
    InvalidServings,
    InvalidEdibleFraction,
    InvalidIngredientCount,
    Overflow,
}

// Checks the shared fixed-point storage range without allowing negatives.
fn in_range(value: i128) -> bool {
    (0..=MAX_MICROS).contains(&value)
}

// Rounds a non-negative ratio once, with ties rounded upward.
// Quotient/remainder avoids an overflowing numerator + denominator/2.
fn rounded_ratio(numerator: i128, denominator: i128) -> Result<i128, NutritionError> {
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let threshold = denominator / 2 + denominator % 2;
    let rounded = quotient
        .checked_add(i128::from(u8::from(remainder >= threshold)))
        .ok_or(NutritionError::Overflow)?;
    if !in_range(rounded) {
        return Err(NutritionError::Overflow);
    }
    Ok(rounded)
}

// Applies an already reviewed edible fraction to an as-purchased gram mass.
// The caller must establish that the factor applies to this food and state.
// Never apply it again to a quantity already expressed as edible mass.
pub fn edible_mass_micros(
    purchased_grams_micros: i128,
    edible_fraction_micros: i128,
) -> Result<i128, NutritionError> {
    if purchased_grams_micros <= 0 || !in_range(purchased_grams_micros) {
        return Err(NutritionError::InvalidQuantity);
    }
    if !(1..=SCALE).contains(&edible_fraction_micros) {
        return Err(NutritionError::InvalidEdibleFraction);
    }
    let product = purchased_grams_micros
        .checked_mul(edible_fraction_micros)
        .ok_or(NutritionError::Overflow)?;
    let edible = rounded_ratio(product, SCALE)?;
    // A positive ingredient line must not silently round down to zero.
    if edible == 0 {
        return Err(NutritionError::InvalidQuantity);
    }
    Ok(edible)
}

// Calculates one nutrient across all ingredient lines. The caller must pass
// every ingredient, even those without a known value, to preserve coverage.
// Products are accumulated before rounding the total and per-serving outputs.
pub fn calculate_nutrient(
    ingredients: &[Contribution],
    servings_micros: i128,
) -> Result<NutrientResult, NutritionError> {
    if ingredients.is_empty() || ingredients.len() > MAX_INGREDIENTS {
        return Err(NutritionError::InvalidIngredientCount);
    }
    if servings_micros <= 0 || !in_range(servings_micros) {
        return Err(NutritionError::InvalidServings);
    }
    let mut numerator = 0_i128;
    let mut known = 0_usize;
    for ingredient in ingredients {
        // Reject invalid quantities even when nutrient data is missing.
        if ingredient.edible_grams_micros <= 0 || !in_range(ingredient.edible_grams_micros) {
            return Err(NutritionError::InvalidQuantity);
        }
        if let Some(amount) = ingredient.per_100g_micros {
            if !in_range(amount) {
                return Err(NutritionError::InvalidNutrient);
            }
            let product = ingredient
                .edible_grams_micros
                .checked_mul(amount)
                .ok_or(NutritionError::Overflow)?;
            numerator = numerator
                .checked_add(product)
                .ok_or(NutritionError::Overflow)?;
            known += 1;
        }
    }
    if known == 0 {
        return Ok(NutrientResult {
            total_micros: None,
            per_serving_micros: None,
            coverage: Coverage::Unknown,
        });
    }
    let total = rounded_ratio(numerator, 100 * SCALE)?;
    // Compute from the unrounded accumulator, not the rounded total.
    let per_serving = rounded_ratio(numerator, 100 * servings_micros)?;
    let coverage = if known == ingredients.len() {
        Coverage::Complete
    } else {
        Coverage::Partial
    };
    Ok(NutrientResult {
        total_micros: Some(total),
        per_serving_micros: Some(per_serving),
        coverage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // All nutrient values here are artificial mathematical fixtures.
    fn line(grams: i128, nutrient: Option<i128>) -> Contribution {
        Contribution {
            edible_grams_micros: grams,
            per_100g_micros: nutrient,
        }
    }

    #[test]
    fn whole_recipe_and_serving() {
        let result = calculate_nutrient(
            &[
                line(600 * SCALE, Some(22_500_000)),
                line(300 * SCALE, Some(7 * SCALE)),
            ],
            4 * SCALE,
        )
        .unwrap();
        assert_eq!(result.total_micros, Some(156 * SCALE));
        assert_eq!(result.per_serving_micros, Some(39 * SCALE));
        assert_eq!(result.coverage, Coverage::Complete);
    }

    #[test]
    fn partial_coverage_retains_known_subtotal() {
        let result = calculate_nutrient(
            &[line(100 * SCALE, Some(2 * SCALE)), line(100 * SCALE, None)],
            2 * SCALE,
        )
        .unwrap();
        assert_eq!(result.total_micros, Some(2 * SCALE));
        assert_eq!(result.per_serving_micros, Some(SCALE));
        assert_eq!(result.coverage, Coverage::Partial);
    }

    #[test]
    fn unknown_is_not_zero() {
        let result = calculate_nutrient(&[line(SCALE, None)], SCALE).unwrap();
        assert_eq!(result.total_micros, None);
        assert_eq!(result.per_serving_micros, None);
        assert_eq!(result.coverage, Coverage::Unknown);
    }

    #[test]
    fn measured_zero_is_known() {
        let result = calculate_nutrient(&[line(SCALE, Some(0))], SCALE).unwrap();
        assert_eq!(result.total_micros, Some(0));
        assert_eq!(result.coverage, Coverage::Complete);
    }

    #[test]
    fn accumulates_before_rounding() {
        // 0.4 micro-unit + 0.4 micro-unit rounds to one micro-unit.
        let result = calculate_nutrient(
            &[line(40 * SCALE, Some(1)), line(40 * SCALE, Some(1))],
            2 * SCALE,
        )
        .unwrap();
        assert_eq!(result.total_micros, Some(1));
        assert_eq!(result.per_serving_micros, Some(0));
    }

    #[test]
    fn fractional_servings_and_half_up_rounding() {
        let result = calculate_nutrient(&[line(50 * SCALE, Some(1))], 500_000).unwrap();
        assert_eq!(result.total_micros, Some(1));
        assert_eq!(result.per_serving_micros, Some(1));
    }

    #[test]
    fn rejects_invalid_quantities_and_nutrients() {
        assert_eq!(
            calculate_nutrient(&[line(0, None)], SCALE),
            Err(NutritionError::InvalidQuantity)
        );
        assert_eq!(
            calculate_nutrient(&[line(SCALE, Some(-1))], SCALE),
            Err(NutritionError::InvalidNutrient)
        );
        assert_eq!(
            calculate_nutrient(&[line(SCALE, Some(MAX_MICROS + 1))], SCALE),
            Err(NutritionError::InvalidNutrient)
        );
    }

    #[test]
    fn rejects_invalid_servings_and_empty_request() {
        assert_eq!(
            calculate_nutrient(&[line(SCALE, Some(1))], 0),
            Err(NutritionError::InvalidServings)
        );
        assert_eq!(
            calculate_nutrient(&[], SCALE),
            Err(NutritionError::InvalidIngredientCount)
        );
        assert_eq!(
            calculate_nutrient(&[line(SCALE, None); MAX_INGREDIENTS + 1], SCALE),
            Err(NutritionError::InvalidIngredientCount)
        );
    }

    #[test]
    fn edible_weight_uses_explicit_fraction() {
        assert_eq!(edible_mass_micros(1_000 * SCALE, 650_000), Ok(650 * SCALE));
        assert_eq!(edible_mass_micros(100 * SCALE, SCALE), Ok(100 * SCALE));
        assert_eq!(
            edible_mass_micros(100 * SCALE, 0),
            Err(NutritionError::InvalidEdibleFraction)
        );
        assert_eq!(
            edible_mass_micros(100 * SCALE, SCALE + 1),
            Err(NutritionError::InvalidEdibleFraction)
        );
    }

    #[test]
    fn overflow_is_reported() {
        assert_eq!(
            calculate_nutrient(
                &[line(MAX_MICROS, Some(MAX_MICROS)); MAX_INGREDIENTS],
                SCALE
            ),
            Err(NutritionError::Overflow)
        );
        assert_eq!(
            calculate_nutrient(&[line(MAX_MICROS, Some(MAX_MICROS))], SCALE),
            Err(NutritionError::Overflow)
        );
    }
}
