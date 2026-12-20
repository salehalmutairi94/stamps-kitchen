//! Exhaust only the subsets explicitly permitted by the caller.
use super::*;
fn annotate(alt: &mut Value, slots: &[calendar::Slot], omitted: &BTreeSet<usize>) {
    let missing: Vec<_> = omitted
        .iter()
        .map(|&n| {
            let s = &slots[n - 1];
            json!({"position":n,"date":s.date,"day":s.day,"meal_type":s.kind,"slot_index":s.index,
 "diner_ids":s.party.iter().map(Uuid::to_string).collect::<Vec<_>>()})
        })
        .collect();
    alt["requested_meal_count"] = json!(slots.len());
    alt["covered_meal_count"] = json!(slots.len() - missing.len());
    alt["uncovered_meal_occasions"] = Value::Array(missing);
    alt["kind"] = json!(if omitted.is_empty() {
        "OPTIONAL_REDUCTIONS"
    } else {
        "PARTIAL"
    });
    alt["requires_acceptance"] = json!(true);
}
pub(super) async fn search(
    tx: &mut Tx,
    h: Uuid,
    input: &InputPlan,
    options: Vec<Vec<&Meal>>,
    slots: &[calendar::Slot],
) -> Result<Value, Failure> {
    let allowed = &input.reducible_meals;
    if allowed.iter().any(|&n| n == 0 || n > slots.len()) {
        return Err(Failure::Invalid);
    }
    let mut full = compare_plans(tx, h, input, options.clone(), slots).await?;
    if let Some(alt) = full.get_mut("alternative") {
        annotate(alt, slots, &BTreeSet::new());
        return Ok(full);
    }
    if allowed.is_empty() || full["status"] != "OVER_BUDGET" {
        return Ok(full);
    }
    for removed in 1..=allowed.len().min(slots.len() - 1) {
        let mut winner = None;
        let mut best = (usize::MAX, i64::MAX);
        for mask in 1usize..(1usize << allowed.len()) {
            if mask.count_ones() as usize != removed {
                continue;
            }
            let omitted: BTreeSet<_> = allowed
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1usize << *i) != 0)
                .map(|(_, n)| *n)
                .collect();
            let keep: Vec<_> = (0..slots.len())
                .filter(|i| !omitted.contains(&(i + 1)))
                .collect();
            let subset = options
                .iter()
                .map(|menu| keep.iter().map(|&i| menu[i]).collect())
                .collect();
            let calendar: Vec<_> = keep.iter().map(|&i| slots[i].clone()).collect();
            let mut trial = compare_plans(tx, h, input, subset, &calendar).await?;
            if trial["status"] == "SEARCH_LIMIT" {
                full["alternative_search"] = json!("SEARCH_LIMIT");
                return Ok(full);
            }
            let mut alt = if trial["status"] == "WITHIN_BUDGET" {
                json!({"meals":trial["meals"],"basket":trial["basket"],"requirements":trial["requirements"],"optional_reductions":[]})
            } else if trial.get("alternative").is_some() {
                trial["alternative"].take()
            } else {
                continue;
            };
            if trial.get("pantry").is_some() && alt.get("pantry").is_none() {
                alt["pantry"] = trial["pantry"].clone();
            }
            let rank = (
                alt["optional_reductions"].as_array().map_or(0, Vec::len),
                alt["basket"]["total_fils"]
                    .as_i64()
                    .ok_or(Failure::Unavailable)?,
            );
            if rank < best {
                best = rank;
                annotate(&mut alt, slots, &omitted);
                winner = Some(alt);
            }
        }
        if let Some(alt) = winner {
            full["alternative"] = alt;
            break;
        }
    }
    Ok(full)
}
