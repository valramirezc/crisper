use crate::domain::{
    DecisionModelWeights, FeedbackAction, FridgeItem, FridgeZone, GroceryItem, ItemCategory,
    ItemSource, ItemStatus, NotificationSettings, Recipe, RecipeIngredient, RecipeOrigin,
    WasteStats,
};
use anyhow::{Context, Result};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BarcodeApiKeys {
    pub ean_search_token: String,
    pub barcode_lookup_key: String,
}

fn default_one_f32() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedProduct {
    pub barcode: String,
    pub name: String,
    pub brand: Option<String>,
    pub category: ItemCategory,
    #[serde(default = "default_one_f32")]
    pub default_quantity: f32,
    pub unit: String,
    pub default_shelf_days: i64,
    pub source: String,
}

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create db directory {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("Failed to open SQLite database at {}", path.display()))?;
        let db = Self { conn };
        db.configure_and_migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.configure_and_migrate()?;
        Ok(db)
    }

    fn configure_and_migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS fridge_items (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                canonical_name TEXT NOT NULL,
                brand TEXT,
                barcode TEXT,
                category TEXT NOT NULL,
                zone TEXT NOT NULL,
                quantity REAL NOT NULL,
                unit TEXT NOT NULL,
                added_on TEXT NOT NULL,
                expires_on TEXT NOT NULL,
                opened_on TEXT,
                source TEXT NOT NULL,
                notes TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'active',
                is_demo INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_items_status_expiry ON fridge_items(status, expires_on);
            CREATE INDEX IF NOT EXISTS idx_items_canonical ON fridge_items(canonical_name);

            CREATE TABLE IF NOT EXISTS recipes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                cuisine TEXT NOT NULL,
                prep_minutes INTEGER NOT NULL,
                servings INTEGER NOT NULL,
                tags_json TEXT NOT NULL,
                ingredients_json TEXT NOT NULL,
                steps_json TEXT NOT NULL,
                origin TEXT NOT NULL,
                favorite INTEGER NOT NULL DEFAULT 0,
                times_cooked INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS groceries (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                canonical_name TEXT NOT NULL,
                aisle TEXT NOT NULL,
                quantity TEXT NOT NULL,
                checked INTEGER NOT NULL DEFAULT 0,
                reason TEXT NOT NULL DEFAULT '',
                unlocked_recipes_json TEXT NOT NULL DEFAULT '[]',
                rescues_items_json TEXT NOT NULL DEFAULT '[]',
                auto_suggested INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS barcode_cache (
                barcode TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                brand TEXT,
                category TEXT NOT NULL,
                default_quantity REAL NOT NULL DEFAULT 1.0,
                unit TEXT NOT NULL,
                default_shelf_days INTEGER NOT NULL,
                source TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS alert_state (
                alert_key TEXT PRIMARY KEY,
                acknowledged INTEGER NOT NULL DEFAULT 0,
                snoozed_until TEXT
            );

            CREATE TABLE IF NOT EXISTS feedback_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                recipe_id TEXT NOT NULL,
                action TEXT NOT NULL,
                recorded_on TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS kv_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );
            "#,
        )?;
        let _ = self.conn.execute(
            "ALTER TABLE barcode_cache ADD COLUMN default_quantity REAL NOT NULL DEFAULT 1.0",
            [],
        );
        Ok(())
    }

    pub fn is_seeded(&self) -> Result<bool> {
        let v: Option<String> = self
            .conn
            .query_row(
                "SELECT value_json FROM kv_settings WHERE key = 'seeded_v1'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(v.is_some())
    }

    pub fn seed_if_empty(&self, today: NaiveDate) -> Result<bool> {
        if self.is_seeded()? {
            return Ok(false);
        }
        for prod in crate::storage::seed::starter_barcodes() {
            self.upsert_barcode_product(&prod)?;
        }
        for recipe in crate::storage::seed::starter_known_recipes() {
            self.upsert_recipe(&recipe)?;
        }
        for recipe in crate::storage::seed::discovery_catalog_recipes() {
            self.upsert_recipe(&recipe)?;
        }
        for item in crate::storage::seed::demo_fridge_items(today) {
            self.upsert_item(&item)?;
        }
        self.set_kv("seeded_v1", &true)?;
        Ok(true)
    }

    pub fn clear_demo_items(&self) -> Result<usize> {
        let n = self
            .conn
            .execute("DELETE FROM fridge_items WHERE is_demo = 1", [])?;
        Ok(n)
    }

    pub fn reset_demo_items(&self, today: NaiveDate) -> Result<()> {
        self.clear_demo_items()?;
        for item in crate::storage::seed::demo_fridge_items(today) {
            self.upsert_item(&item)?;
        }
        Ok(())
    }

    // ---- Fridge Items ----

    pub fn upsert_item(&self, item: &FridgeItem) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO fridge_items (
                id, name, canonical_name, brand, barcode, category, zone,
                quantity, unit, added_on, expires_on, opened_on, source,
                notes, status, is_demo
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                canonical_name = excluded.canonical_name,
                brand = excluded.brand,
                barcode = excluded.barcode,
                category = excluded.category,
                zone = excluded.zone,
                quantity = excluded.quantity,
                unit = excluded.unit,
                added_on = excluded.added_on,
                expires_on = excluded.expires_on,
                opened_on = excluded.opened_on,
                source = excluded.source,
                notes = excluded.notes,
                status = excluded.status,
                is_demo = excluded.is_demo
            "#,
            params![
                item.id,
                item.name,
                item.canonical_name,
                item.brand,
                item.barcode,
                item.category.as_str(),
                item.zone.as_str(),
                item.quantity,
                item.unit,
                item.added_on.format("%Y-%m-%d").to_string(),
                item.expires_on.format("%Y-%m-%d").to_string(),
                item.opened_on.map(|d| d.format("%Y-%m-%d").to_string()),
                item.source.as_str(),
                item.notes,
                item.status.as_str(),
                if item.is_demo { 1 } else { 0 },
            ],
        )?;
        Ok(())
    }

    pub fn list_active_items(&self) -> Result<Vec<FridgeItem>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, name, canonical_name, brand, barcode, category, zone,
                   quantity, unit, added_on, expires_on, opened_on, source,
                   notes, status, is_demo
            FROM fridge_items
            WHERE status = 'active'
            ORDER BY expires_on ASC, name ASC
            "#,
        )?;
        let rows = stmt.query_map([], map_item_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_item(&self, id: &str) -> Result<Option<FridgeItem>> {
        self.conn
            .query_row(
                r#"
                SELECT id, name, canonical_name, brand, barcode, category, zone,
                       quantity, unit, added_on, expires_on, opened_on, source,
                       notes, status, is_demo
                FROM fridge_items WHERE id = ?1
                "#,
                params![id],
                map_item_row,
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn set_item_status(&self, id: &str, status: ItemStatus) -> Result<()> {
        self.conn.execute(
            "UPDATE fridge_items SET status = ?1 WHERE id = ?2",
            params![status.as_str(), id],
        )?;
        Ok(())
    }

    pub fn delete_item(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM fridge_items WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn waste_stats(&self, today: NaiveDate, lead_days: i64) -> Result<WasteStats> {
        let mut stats = WasteStats::default();
        let mut stmt = self
            .conn
            .prepare("SELECT status, expires_on FROM fridge_items")?;
        let rows = stmt.query_map([], |row| {
            let status: String = row.get(0)?;
            let expires: String = row.get(1)?;
            Ok((status, expires))
        })?;
        for row in rows {
            let (status, expires_str) = row?;
            match status.as_str() {
                "consumed" => stats.consumed_count += 1,
                "wasted" => stats.wasted_count += 1,
                _ => {
                    stats.active_count += 1;
                    if let Ok(d) = NaiveDate::parse_from_str(&expires_str, "%Y-%m-%d") {
                        let days_left = (d - today).num_days();
                        if days_left < 0 {
                            stats.expired_count += 1;
                        } else if days_left <= lead_days {
                            stats.expiring_soon_count += 1;
                        }
                    }
                }
            }
        }
        Ok(stats)
    }

    // ---- Recipes ----

    pub fn upsert_recipe(&self, r: &Recipe) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO recipes (
                id, title, cuisine, prep_minutes, servings, tags_json,
                ingredients_json, steps_json, origin, favorite, times_cooked
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                cuisine = excluded.cuisine,
                prep_minutes = excluded.prep_minutes,
                servings = excluded.servings,
                tags_json = excluded.tags_json,
                ingredients_json = excluded.ingredients_json,
                steps_json = excluded.steps_json,
                origin = excluded.origin,
                favorite = excluded.favorite,
                times_cooked = excluded.times_cooked
            "#,
            params![
                r.id,
                r.title,
                r.cuisine,
                r.prep_minutes,
                r.servings,
                serde_json::to_string(&r.tags)?,
                serde_json::to_string(&r.ingredients)?,
                serde_json::to_string(&r.steps)?,
                r.origin.as_str(),
                if r.favorite { 1 } else { 0 },
                r.times_cooked,
            ],
        )?;
        Ok(())
    }

    pub fn list_recipes(&self) -> Result<Vec<Recipe>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, title, cuisine, prep_minutes, servings, tags_json,
                   ingredients_json, steps_json, origin, favorite, times_cooked
            FROM recipes
            ORDER BY CASE origin WHEN 'known' THEN 0 WHEN 'composed' THEN 1 ELSE 2 END, title ASC
            "#,
        )?;
        let rows = stmt.query_map([], |row| {
            let tags_json: String = row.get(5)?;
            let ingredients_json: String = row.get(6)?;
            let steps_json: String = row.get(7)?;
            let origin_str: String = row.get(8)?;
            let fav: i64 = row.get(9)?;
            let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
            let ingredients: Vec<RecipeIngredient> =
                serde_json::from_str(&ingredients_json).unwrap_or_default();
            let steps: Vec<String> = serde_json::from_str(&steps_json).unwrap_or_default();
            Ok(Recipe {
                id: row.get(0)?,
                title: row.get(1)?,
                cuisine: row.get(2)?,
                prep_minutes: row.get(3)?,
                servings: row.get(4)?,
                tags,
                ingredients,
                steps,
                origin: RecipeOrigin::from_str_lossy(&origin_str),
                favorite: fav != 0,
                times_cooked: row.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_recipe(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM recipes WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn record_feedback(
        &self,
        recipe_id: &str,
        action: FeedbackAction,
        today: NaiveDate,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO feedback_log (recipe_id, action, recorded_on) VALUES (?1, ?2, ?3)",
            params![
                recipe_id,
                action.as_str(),
                today.format("%Y-%m-%d").to_string()
            ],
        )?;
        if action == FeedbackAction::Cooked {
            self.conn.execute(
                "UPDATE recipes SET times_cooked = times_cooked + 1 WHERE id = ?1",
                params![recipe_id],
            )?;
        }
        if action == FeedbackAction::SavedToKnown {
            self.conn.execute(
                "UPDATE recipes SET origin = 'known', favorite = 1 WHERE id = ?1",
                params![recipe_id],
            )?;
        }
        Ok(())
    }

    // ---- Groceries ----

    pub fn upsert_grocery(&self, g: &GroceryItem) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO groceries (
                id, name, canonical_name, aisle, quantity, checked, reason,
                unlocked_recipes_json, rescues_items_json, auto_suggested
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                canonical_name = excluded.canonical_name,
                aisle = excluded.aisle,
                quantity = excluded.quantity,
                checked = excluded.checked,
                reason = excluded.reason,
                unlocked_recipes_json = excluded.unlocked_recipes_json,
                rescues_items_json = excluded.rescues_items_json,
                auto_suggested = excluded.auto_suggested
            "#,
            params![
                g.id,
                g.name,
                g.canonical_name,
                g.aisle,
                g.quantity,
                if g.checked { 1 } else { 0 },
                g.reason,
                serde_json::to_string(&g.unlocked_recipes)?,
                serde_json::to_string(&g.rescues_items)?,
                if g.auto_suggested { 1 } else { 0 },
            ],
        )?;
        Ok(())
    }

    pub fn list_groceries(&self) -> Result<Vec<GroceryItem>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, name, canonical_name, aisle, quantity, checked, reason,
                   unlocked_recipes_json, rescues_items_json, auto_suggested
            FROM groceries
            ORDER BY checked ASC, aisle ASC, name ASC
            "#,
        )?;
        let rows = stmt.query_map([], |row| {
            let checked: i64 = row.get(5)?;
            let unlocked_json: String = row.get(7)?;
            let rescues_json: String = row.get(8)?;
            let auto: i64 = row.get(9)?;
            Ok(GroceryItem {
                id: row.get(0)?,
                name: row.get(1)?,
                canonical_name: row.get(2)?,
                aisle: row.get(3)?,
                quantity: row.get(4)?,
                checked: checked != 0,
                reason: row.get(6)?,
                unlocked_recipes: serde_json::from_str(&unlocked_json).unwrap_or_default(),
                rescues_items: serde_json::from_str(&rescues_json).unwrap_or_default(),
                auto_suggested: auto != 0,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_grocery(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM groceries WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_checked_groceries(&self) -> Result<usize> {
        let n = self
            .conn
            .execute("DELETE FROM groceries WHERE checked = 1", [])?;
        Ok(n)
    }

    // ---- Barcode cache ----

    pub fn upsert_barcode_product(&self, p: &CachedProduct) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO barcode_cache (
                barcode, name, brand, category, default_quantity, unit, default_shelf_days, source
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(barcode) DO UPDATE SET
                name = excluded.name,
                brand = excluded.brand,
                category = excluded.category,
                default_quantity = excluded.default_quantity,
                unit = excluded.unit,
                default_shelf_days = excluded.default_shelf_days,
                source = excluded.source
            "#,
            params![
                p.barcode,
                p.name,
                p.brand,
                p.category.as_str(),
                p.default_quantity,
                p.unit,
                p.default_shelf_days,
                p.source,
            ],
        )?;
        Ok(())
    }

    pub fn lookup_barcode(&self, barcode: &str) -> Result<Option<CachedProduct>> {
        let clean = barcode.trim();
        self.conn
            .query_row(
                r#"
                SELECT barcode, name, brand, category, default_quantity, unit, default_shelf_days, source
                FROM barcode_cache WHERE barcode = ?1
                "#,
                params![clean],
                |row| {
                    let cat: String = row.get(3)?;
                    let q: f32 = row.get(4)?;
                    Ok(CachedProduct {
                        barcode: row.get(0)?,
                        name: row.get(1)?,
                        brand: row.get(2)?,
                        category: ItemCategory::from_str_lossy(&cat),
                        default_quantity: if q > 0.0 { q } else { 1.0 },
                        unit: row.get(5)?,
                        default_shelf_days: row.get(6)?,
                        source: row.get(7)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    // ---- Alert State ----

    pub fn get_alert_state(&self, key: &str) -> Result<(bool, Option<NaiveDate>)> {
        let row: Option<(i64, Option<String>)> = self
            .conn
            .query_row(
                "SELECT acknowledged, snoozed_until FROM alert_state WHERE alert_key = ?1",
                params![key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((ack, snooze)) = row {
            let snoozed_until =
                snooze.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok());
            Ok((ack != 0, snoozed_until))
        } else {
            Ok((false, None))
        }
    }

    pub fn acknowledge_alert(&self, key: &str) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO alert_state (alert_key, acknowledged, snoozed_until)
            VALUES (?1, 1, NULL)
            ON CONFLICT(alert_key) DO UPDATE SET acknowledged = 1
            "#,
            params![key],
        )?;
        Ok(())
    }

    pub fn snooze_alert(&self, key: &str, until: NaiveDate) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO alert_state (alert_key, acknowledged, snoozed_until)
            VALUES (?1, 0, ?2)
            ON CONFLICT(alert_key) DO UPDATE SET acknowledged = 0, snoozed_until = excluded.snoozed_until
            "#,
            params![key, until.format("%Y-%m-%d").to_string()],
        )?;
        Ok(())
    }

    // ---- Settings & Model Weights ----

    fn set_kv<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)?;
        self.conn.execute(
            r#"
            INSERT INTO kv_settings (key, value_json) VALUES (?1, ?2)
            ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json
            "#,
            params![key, json],
        )?;
        Ok(())
    }

    fn get_kv<T: for<'de> Deserialize<'de>>(&self, key: &str) -> Result<Option<T>> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value_json FROM kv_settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        match raw {
            Some(s) => Ok(Some(serde_json::from_str(&s)?)),
            None => Ok(None),
        }
    }

    pub fn load_notification_settings(&self) -> Result<NotificationSettings> {
        Ok(self.get_kv("notification_settings")?.unwrap_or_default())
    }

    pub fn save_notification_settings(&self, s: &NotificationSettings) -> Result<()> {
        self.set_kv("notification_settings", s)
    }

    pub fn load_model_weights(&self) -> Result<DecisionModelWeights> {
        Ok(self.get_kv("decision_weights")?.unwrap_or_default())
    }

    pub fn save_model_weights(&self, w: &DecisionModelWeights) -> Result<()> {
        self.set_kv("decision_weights", w)
    }

    pub fn load_barcode_api_keys(&self) -> Result<BarcodeApiKeys> {
        Ok(self.get_kv("barcode_api_keys")?.unwrap_or_default())
    }

    pub fn save_barcode_api_keys(&self, keys: &BarcodeApiKeys) -> Result<()> {
        self.set_kv("barcode_api_keys", keys)
    }

    pub fn export_snapshot_json(&self) -> Result<String> {
        let items = self.list_active_items()?;
        let recipes = self.list_recipes()?;
        let groceries = self.list_groceries()?;
        let payload = serde_json::json!({
            "version": 1,
            "items": items,
            "recipes": recipes,
            "groceries": groceries,
        });
        Ok(serde_json::to_string_pretty(&payload)?)
    }
}

fn map_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<FridgeItem> {
    let cat: String = row.get(5)?;
    let zone: String = row.get(6)?;
    let added_str: String = row.get(9)?;
    let expires_str: String = row.get(10)?;
    let opened_str: Option<String> = row.get(11)?;
    let source_str: String = row.get(12)?;
    let status_str: String = row.get(14)?;
    let is_demo: i64 = row.get(15)?;
    let fallback = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    Ok(FridgeItem {
        id: row.get(0)?,
        name: row.get(1)?,
        canonical_name: row.get(2)?,
        brand: row.get(3)?,
        barcode: row.get(4)?,
        category: ItemCategory::from_str_lossy(&cat),
        zone: FridgeZone::from_str_lossy(&zone),
        quantity: row.get(7)?,
        unit: row.get(8)?,
        added_on: NaiveDate::parse_from_str(&added_str, "%Y-%m-%d").unwrap_or(fallback),
        expires_on: NaiveDate::parse_from_str(&expires_str, "%Y-%m-%d").unwrap_or(fallback),
        opened_on: opened_str.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()),
        source: ItemSource::from_str_lossy(&source_str),
        notes: row.get(13)?,
        status: ItemStatus::from_str_lossy(&status_str),
        is_demo: is_demo != 0,
    })
}
