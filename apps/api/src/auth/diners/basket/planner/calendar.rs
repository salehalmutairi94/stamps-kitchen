use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Occasion {
    date: String,
    meal_type: String,
    slot_index: usize,
    diner_ids: Vec<String>,
}
#[derive(Clone)]
pub(super) struct Slot {
    pub day: usize,
    pub date: Option<String>,
    pub kind: String,
    pub index: usize,
    pub party: Vec<Uuid>,
}

pub(super) async fn expand(
    tx: &mut Tx,
    input: &InputPlan,
    mut diners: Vec<Uuid>,
) -> Result<Vec<Slot>, Failure> {
    diners.sort_unstable();
    let mut dates = Vec::new();
    if let Some(start) = &input.start_date {
        if start.len() != 10 || !start.is_ascii() {
            return Err(Failure::Invalid);
        }
        dates = sqlx::query_scalar::<_, String>(
            "SELECT CASE WHEN $1::text ~ '^[1-9][0-9]{3}-[0-9]{2}-[0-9]{2}$'
 AND pg_input_is_valid($1::text,'date') THEN to_char($1::text::date+d,'YYYY-MM-DD') ELSE '' END
 FROM generate_series(0,$2::int-1) d ORDER BY d",
        )
        .bind(start)
        .bind(input.days as i32)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        if dates.first() != Some(start) || dates.iter().any(|s| s.len() != 10) {
            return Err(Failure::Invalid);
        }
    } else if input.days > 7 || input.occasions.is_some() {
        return Err(Failure::Invalid);
    }
    let snacks = input.snack_occasions_per_day.unwrap_or(1);
    if !(1..=3).contains(&snacks)
        || (snacks > 1 && !input.meal_types.iter().any(|k| k == "SNACK"))
        || input
            .repeat_every_days
            .is_some_and(|n| n == 0 || n > input.days)
    {
        return Err(Failure::Invalid);
    }
    let mut slots = Vec::new();
    if let Some(entries) = &input.occasions {
        if entries.is_empty() || entries.len() > 180 {
            return Err(Failure::Invalid);
        }
        let mut seen = BTreeSet::new();
        let mut attending = BTreeSet::new();
        for e in entries {
            let day = dates
                .iter()
                .position(|d| d == &e.date)
                .ok_or(Failure::Invalid)?
                + 1;
            let mut party = e
                .diner_ids
                .iter()
                .map(|s| parse_id(s))
                .collect::<Result<Vec<_>, _>>()?;
            party.sort_unstable();
            let allowed = if e.meal_type == "SNACK" { snacks } else { 1 };
            if !input.meal_types.contains(&e.meal_type)
                || !(1..=allowed).contains(&e.slot_index)
                || party.is_empty()
                || party.windows(2).any(|w| w[0] == w[1])
                || party.iter().any(|id| !diners.contains(id))
                || !seen.insert((day, e.meal_type.as_str(), e.slot_index))
            {
                return Err(Failure::Invalid);
            }
            attending.extend(party.iter().copied());
            slots.push(Slot {
                day,
                date: Some(e.date.clone()),
                kind: e.meal_type.clone(),
                index: e.slot_index,
                party,
            });
        }
        if attending.len() != diners.len()
            || input
                .meal_types
                .iter()
                .any(|k| !slots.iter().any(|s| &s.kind == k))
            || slots
                .iter()
                .any(|s| s.index > 1 && !seen.contains(&(s.day, s.kind.as_str(), s.index - 1)))
        {
            return Err(Failure::Invalid);
        }
        slots.sort_by_key(|s| {
            (
                s.day,
                input.meal_types.iter().position(|m| m == &s.kind),
                s.index,
            )
        });
    } else {
        for day in 1..=input.days {
            for kind in &input.meal_types {
                let count = if kind == "SNACK" { snacks } else { 1 };
                for index in 1..=count {
                    slots.push(Slot {
                        day,
                        date: dates.get(day - 1).cloned(),
                        kind: kind.clone(),
                        index,
                        party: diners.clone(),
                    });
                }
            }
        }
    }
    Ok(slots)
}
