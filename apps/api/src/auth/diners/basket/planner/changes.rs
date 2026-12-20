//! One-based positions refer to the ordered meals of a private saved revision.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Changes {
    plan_id: String,
    revision: i32,
    #[serde(default)]
    lock: Vec<usize>,
    #[serde(default)]
    replace: Vec<usize>,
}
impl Changes {
    pub(super) fn validate(&self) -> Result<(), Failure> {
        parse_id(&self.plan_id)?;
        let mut unique = BTreeSet::new();
        if self.revision < 1
            || self.lock.is_empty() && self.replace.is_empty()
            || self
                .lock
                .iter()
                .chain(&self.replace)
                .any(|&n| !(1..=180).contains(&n) || !unique.insert(n))
        {
            return Err(Failure::Invalid);
        }
        Ok(())
    }
    pub(super) async fn constrain(
        &self,
        tx: &mut Tx,
        h: Uuid,
        actor: Uuid,
        slots: &[calendar::Slot],
        layout: &[usize],
        candidates: &mut [Vec<Meal>],
    ) -> Result<(), Failure> {
        let text = sqlx::query_scalar::<_, String>(
            "SELECT (snapshot->'meals')::text FROM household.plan_revisions
 WHERE household_id=$1 AND author_id=$2 AND plan_id=$3 AND revision=$4",
        )
        .bind(h)
        .bind(actor)
        .bind(parse_id(&self.plan_id)?)
        .bind(self.revision)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?
        .ok_or(Failure::Invalid)?;
        let previous: Vec<Value> = serde_json::from_str(&text).map_err(|_| Failure::Unavailable)?;
        if previous.len() != slots.len() {
            return Err(Failure::Invalid);
        }
        for (old, s) in previous.iter().zip(slots) {
            if old["day"] != s.day
                || old["meal_type"] != s.kind
                || old["slot_index"].as_u64().unwrap_or(1) != s.index as u64
                || old["date"].as_str() != s.date.as_deref()
            {
                return Err(Failure::Invalid);
            }
        }
        for &n in self.lock.iter().chain(&self.replace) {
            let old = previous.get(n - 1).ok_or(Failure::Invalid)?;
            let fixed = self.lock.contains(&n);
            candidates[layout[n - 1]].retain(|m| {
                if fixed {
                    m.details["recipe_id"] == old["recipe_id"]
                        && m.details["version_id"] == old["version_id"]
                        && m.details["method_id"] == old["method_id"]
                } else {
                    m.details["recipe_id"] != old["recipe_id"]
                }
            });
        }
        Ok(())
    }
}
