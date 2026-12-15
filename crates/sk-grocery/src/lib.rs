use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
pub use uuid::Uuid;

// Public DTOs match the approved OpenAPI response shapes.
#[derive(Debug, Serialize, FromRow)]
pub struct Category {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub code: String,
    pub name_en: String,
    pub name_ar: String,
    pub department: String,
    pub active: bool,
}

#[derive(Debug, Serialize, FromRow)]
pub struct ItemType {
    pub id: Uuid,
    pub category_id: Uuid,
    pub code: String,
    pub name_en: String,
    pub name_ar: String,
    pub base_unit_id: Uuid,
    pub is_edible: bool,
    pub active: bool,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Ingredient {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub preparation_state: String,
    pub base_dimension: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Unit {
    pub id: Uuid,
    pub code: String,
    pub dimension: String,
    pub name: String,
}

// Every collection uses the same paginated response contract.
#[derive(Debug, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    resource: String,
    scope: Option<Uuid>,
    q: String,
    arabic: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    filter: Filter,
    after: String,
}

#[derive(Debug)]
pub enum CatalogueError {
    InvalidInput,
    Database(sqlx::Error),
}

impl From<sqlx::Error> for CatalogueError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

// Holds validated pagination and search parameters.
pub struct Search {
    filter: Filter,
    limit: i64,
    after: String,
}

impl Search {
    pub fn new(
        resource: &str,
        scope: Option<Uuid>,
        q: Option<String>,
        limit: Option<u16>,
        cursor: Option<String>,
        arabic: bool,
    ) -> Result<Self, CatalogueError> {
        // Restrict resource names and bound request sizes.
        let limit = limit.unwrap_or(20);
        let q = q.unwrap_or_default().trim().to_owned();
        if !(1..=100).contains(&limit) || q.chars().count() > 100 || q.contains('\0') {
            return Err(CatalogueError::InvalidInput);
        }
        let filter = Filter {
            resource: resource.to_owned(),
            scope,
            q,
            arabic,
        };
        // Cursor is an encoded public position, not an authentication credential.
        // Reject malformed cursors and cursors used with different filters.
        let after = if let Some(encoded) = cursor {
            if encoded.len() > 4096 {
                return Err(CatalogueError::InvalidInput);
            }
            let bytes = URL_SAFE_NO_PAD
                .decode(encoded)
                .map_err(|_| CatalogueError::InvalidInput)?;
            let cursor: Cursor =
                serde_json::from_slice(&bytes).map_err(|_| CatalogueError::InvalidInput)?;
            if cursor.filter != filter
                || cursor.after.is_empty()
                || cursor.after.len() > 128
                || !cursor
                    .after
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            {
                return Err(CatalogueError::InvalidInput);
            }
            cursor.after
        } else {
            String::new()
        };
        Ok(Self {
            filter,
            limit: i64::from(limit),
            after,
        })
    }

    // Fetch one extra row to determine whether a next page exists.
    fn page<T>(
        &self,
        mut items: Vec<T>,
        code: impl Fn(&T) -> &str,
    ) -> Result<Page<T>, CatalogueError> {
        let next_cursor = if items.len() > self.limit as usize {
            items.pop();
            let last = items.last().ok_or(CatalogueError::InvalidInput)?;
            let cursor = Cursor {
                filter: self.filter.clone(),
                after: code(last).to_owned(),
            };
            let bytes = serde_json::to_vec(&cursor).map_err(|_| CatalogueError::InvalidInput)?;
            Some(URL_SAFE_NO_PAD.encode(bytes))
        } else {
            None
        };
        Ok(Page { items, next_cursor })
    }
}

// Browse roots by default; search all active categories when q is supplied.
pub async fn categories(db: &PgPool, s: &Search) -> Result<Page<Category>, CatalogueError> {
    let rows = sqlx::query_as::<_, Category>(
        r#"
        SELECT id,parent_id,code,name_en,name_ar,department,active
        FROM grocery.v_active_categories
        WHERE ( ($1::uuid IS NOT NULL AND parent_id = $1)
             OR ($1::uuid IS NULL AND ($2 <> '' OR parent_id IS NULL)) )
          AND (strpos(grocery.normalize_name(name_en),grocery.normalize_name($2)) > 0
            OR strpos(grocery.normalize_name(name_ar),grocery.normalize_name($2)) > 0)
          AND code COLLATE "C" > $3
        ORDER BY code COLLATE "C" LIMIT $4
    "#,
    )
    .bind(s.filter.scope)
    .bind(&s.filter.q)
    .bind(&s.after)
    .bind(s.limit + 1)
    .fetch_all(db)
    .await?;
    s.page(rows, |row| row.code.as_str())
}

// Search item names and aliases, optionally inside a single category.
pub async fn item_types(db: &PgPool, s: &Search) -> Result<Page<ItemType>, CatalogueError> {
    let rows = sqlx::query_as::<_, ItemType>(r#"
        SELECT i.id,i.category_id,i.code,i.name_en,i.name_ar,i.base_unit_id,i.is_edible,i.active
        FROM grocery.v_active_item_types i
        WHERE ($1::uuid IS NULL OR i.category_id = $1)
          AND (strpos(grocery.normalize_name(i.name_en),grocery.normalize_name($2)) > 0
            OR strpos(grocery.normalize_name(i.name_ar),grocery.normalize_name($2)) > 0
            OR EXISTS (SELECT 1 FROM grocery.item_type_aliases a
                WHERE a.item_type_id=i.id AND strpos(a.normalized_alias,grocery.normalize_name($2)) > 0))
          AND i.code COLLATE "C" > $3
        ORDER BY i.code COLLATE "C" LIMIT $4
    "#)
    .bind(s.filter.scope).bind(&s.filter.q).bind(&s.after).bind(s.limit + 1)
    .fetch_all(db).await?;
    s.page(rows, |row| row.code.as_str())
}

// Ingredient search returns only edible variants in the requested language.
pub async fn ingredients(db: &PgPool, s: &Search) -> Result<Page<Ingredient>, CatalogueError> {
    let rows = sqlx::query_as::<_, Ingredient>(r#"
        SELECT i.id,i.code,CASE WHEN $1 THEN i.name_ar ELSE i.name_en END AS name,
               i.preparation_state,i.base_dimension
        FROM food.v_active_ingredients i
        WHERE (strpos(grocery.normalize_name(i.name_en),grocery.normalize_name($2)) > 0
            OR strpos(grocery.normalize_name(i.name_ar),grocery.normalize_name($2)) > 0
            OR EXISTS (SELECT 1 FROM food.ingredient_aliases a
                WHERE a.ingredient_id=i.id AND strpos(a.normalized_alias,grocery.normalize_name($2)) > 0))
          AND i.code COLLATE "C" > $3
        ORDER BY i.code COLLATE "C" LIMIT $4
    "#)
    .bind(s.filter.arabic).bind(&s.filter.q).bind(&s.after).bind(s.limit + 1)
    .fetch_all(db).await?;
    s.page(rows, |row| row.code.as_str())
}

// Fetch an exact ingredient; inactive records are not exposed.
pub async fn ingredient(
    db: &PgPool,
    id: Uuid,
    arabic: bool,
) -> Result<Option<Ingredient>, CatalogueError> {
    Ok(sqlx::query_as::<_, Ingredient>(r#"
        SELECT id,code,CASE WHEN $1 THEN name_ar ELSE name_en END AS name,preparation_state,base_dimension
        FROM food.v_active_ingredients WHERE id=$2
    "#).bind(arabic).bind(id).fetch_optional(db).await?)
}

// List measurement units without attempting cross-dimensional conversions.
pub async fn units(db: &PgPool, s: &Search) -> Result<Page<Unit>, CatalogueError> {
    let rows = sqlx::query_as::<_, Unit>(
        r#"
        SELECT id,code,dimension,CASE WHEN $1 THEN name_ar ELSE name_en END AS name
        FROM food.units WHERE active
          AND (strpos(grocery.normalize_name(name_en),grocery.normalize_name($2)) > 0
            OR strpos(grocery.normalize_name(name_ar),grocery.normalize_name($2)) > 0
            OR strpos(lower(code),lower($2)) > 0)
          AND code COLLATE "C" > $3
        ORDER BY code COLLATE "C" LIMIT $4
    "#,
    )
    .bind(s.filter.arabic)
    .bind(&s.filter.q)
    .bind(&s.after)
    .bind(s.limit + 1)
    .fetch_all(db)
    .await?;
    s.page(rows, |row| row.code.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_page_size() {
        assert!(Search::new("items", None, None, Some(101), None, false).is_err());
        assert!(Search::new("items", None, None, Some(0), None, false).is_err());
    }

    #[test]
    fn cursor_round_trip_and_filter_isolation() {
        let search = Search::new("items", None, Some("بيض".into()), Some(1), None, true).unwrap();
        let page = search
            .page(vec!["EGG".to_owned(), "RICE".to_owned()], String::as_str)
            .unwrap();
        assert_eq!(page.items, vec!["EGG"]);
        let cursor = page.next_cursor.unwrap();
        let same = Search::new(
            "items",
            None,
            Some("بيض".into()),
            Some(1),
            Some(cursor.clone()),
            true,
        )
        .unwrap();
        assert_eq!(same.after, "EGG");
        assert!(
            Search::new(
                "items",
                None,
                Some("rice".into()),
                Some(1),
                Some(cursor),
                true
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_malformed_cursor() {
        assert!(Search::new("items", None, None, None, Some("!!!".into()), false).is_err());
    }
}
