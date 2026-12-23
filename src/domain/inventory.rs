use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FridgeZone {
    TopShelf,
    MiddleShelf,
    Crisper,
    Door,
    Freezer,
    Pantry,
}

impl FridgeZone {
    pub const ALL: &'static [FridgeZone] = &[
        FridgeZone::TopShelf,
        FridgeZone::MiddleShelf,
        FridgeZone::Crisper,
        FridgeZone::Door,
        FridgeZone::Freezer,
        FridgeZone::Pantry,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FridgeZone::TopShelf => "Top Shelf",
            FridgeZone::MiddleShelf => "Middle Shelf",
            FridgeZone::Crisper => "Crisper Drawer",
            FridgeZone::Door => "Door",
            FridgeZone::Freezer => "Freezer",
            FridgeZone::Pantry => "Pantry",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            FridgeZone::TopShelf => "Top",
            FridgeZone::MiddleShelf => "Middle",
            FridgeZone::Crisper => "Crisper",
            FridgeZone::Door => "Door",
            FridgeZone::Freezer => "Freezer",
            FridgeZone::Pantry => "Pantry",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            FridgeZone::TopShelf => "top_shelf",
            FridgeZone::MiddleShelf => "middle_shelf",
            FridgeZone::Crisper => "crisper",
            FridgeZone::Door => "door",
            FridgeZone::Freezer => "freezer",
            FridgeZone::Pantry => "pantry",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "top_shelf" | "top shelf" | "top" => FridgeZone::TopShelf,
            "middle_shelf" | "middle shelf" | "middle" => FridgeZone::MiddleShelf,
            "crisper" | "crisper drawer" | "drawer" => FridgeZone::Crisper,
            "door" => FridgeZone::Door,
            "freezer" => FridgeZone::Freezer,
            "pantry" => FridgeZone::Pantry,
            _ => FridgeZone::MiddleShelf,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemCategory {
    Produce,
    Dairy,
    Eggs,
    MeatFish,
    Prepared,
    Bakery,
    Drinks,
    Condiments,
    GrainsDry,
    Other,
}

impl ItemCategory {
    pub const ALL: &'static [ItemCategory] = &[
        ItemCategory::Produce,
        ItemCategory::Dairy,
        ItemCategory::Eggs,
        ItemCategory::MeatFish,
        ItemCategory::Prepared,
        ItemCategory::Bakery,
        ItemCategory::Drinks,
        ItemCategory::Condiments,
        ItemCategory::GrainsDry,
        ItemCategory::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ItemCategory::Produce => "Produce",
            ItemCategory::Dairy => "Dairy",
            ItemCategory::Eggs => "Eggs",
            ItemCategory::MeatFish => "Meat & Fish",
            ItemCategory::Prepared => "Prepared",
            ItemCategory::Bakery => "Bakery",
            ItemCategory::Drinks => "Drinks",
            ItemCategory::Condiments => "Condiments",
            ItemCategory::GrainsDry => "Grains & Dry",
            ItemCategory::Other => "Other",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ItemCategory::Produce => "produce",
            ItemCategory::Dairy => "dairy",
            ItemCategory::Eggs => "eggs",
            ItemCategory::MeatFish => "meat_fish",
            ItemCategory::Prepared => "prepared",
            ItemCategory::Bakery => "bakery",
            ItemCategory::Drinks => "drinks",
            ItemCategory::Condiments => "condiments",
            ItemCategory::GrainsDry => "grains_dry",
            ItemCategory::Other => "other",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "produce" | "veg" | "vegetable" | "vegetables" | "fruit" => ItemCategory::Produce,
            "dairy" | "milk" | "cheese" | "yogurt" => ItemCategory::Dairy,
            "eggs" | "egg" => ItemCategory::Eggs,
            "meat_fish" | "meat" | "fish" | "seafood" | "protein" => ItemCategory::MeatFish,
            "prepared" | "leftovers" | "deli" => ItemCategory::Prepared,
            "bakery" | "bread" => ItemCategory::Bakery,
            "drinks" | "beverage" | "drink" => ItemCategory::Drinks,
            "condiments" | "sauce" | "condiment" => ItemCategory::Condiments,
            "grains_dry" | "grains" | "pasta" | "pantry" | "dry" => ItemCategory::GrainsDry,
            _ => ItemCategory::Other,
        }
    }

    pub fn default_zone(self) -> FridgeZone {
        match self {
            ItemCategory::Produce => FridgeZone::Crisper,
            ItemCategory::Dairy | ItemCategory::Eggs => FridgeZone::TopShelf,
            ItemCategory::MeatFish => FridgeZone::MiddleShelf,
            ItemCategory::Prepared => FridgeZone::TopShelf,
            ItemCategory::Bakery => FridgeZone::Pantry,
            ItemCategory::Drinks | ItemCategory::Condiments => FridgeZone::Door,
            ItemCategory::GrainsDry => FridgeZone::Pantry,
            ItemCategory::Other => FridgeZone::MiddleShelf,
        }
    }

    /// Typical unopened shelf life in days.
    pub fn default_shelf_life_days(self) -> i64 {
        match self {
            ItemCategory::Produce => 6,
            ItemCategory::Dairy => 10,
            ItemCategory::Eggs => 21,
            ItemCategory::MeatFish => 3,
            ItemCategory::Prepared => 4,
            ItemCategory::Bakery => 5,
            ItemCategory::Drinks => 14,
            ItemCategory::Condiments => 60,
            ItemCategory::GrainsDry => 180,
            ItemCategory::Other => 14,
        }
    }

    /// Typical remaining shelf life in days once opened.
    pub fn opened_max_days(self) -> i64 {
        match self {
            ItemCategory::Produce => 4,
            ItemCategory::Dairy => 4,
            ItemCategory::Eggs => 14,
            ItemCategory::MeatFish => 2,
            ItemCategory::Prepared => 3,
            ItemCategory::Bakery => 3,
            ItemCategory::Drinks => 5,
            ItemCategory::Condiments => 30,
            ItemCategory::GrainsDry => 90,
            ItemCategory::Other => 7,
        }
    }

    pub fn aisle_name(self) -> &'static str {
        match self {
            ItemCategory::Produce => "Produce",
            ItemCategory::Dairy | ItemCategory::Eggs => "Dairy & Eggs",
            ItemCategory::MeatFish => "Meat & Seafood",
            ItemCategory::Prepared => "Deli & Prepared",
            ItemCategory::Bakery => "Bakery",
            ItemCategory::Drinks => "Beverages",
            ItemCategory::Condiments => "Condiments & Oils",
            ItemCategory::GrainsDry => "Pasta, Grains & Dry",
            ItemCategory::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemSource {
    Manual,
    Barcode,
    Photo,
    Grocery,
}

impl ItemSource {
    pub fn label(self) -> &'static str {
        match self {
            ItemSource::Manual => "Manual",
            ItemSource::Barcode => "Barcode",
            ItemSource::Photo => "Photo",
            ItemSource::Grocery => "Grocery",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ItemSource::Manual => "manual",
            ItemSource::Barcode => "barcode",
            ItemSource::Photo => "photo",
            ItemSource::Grocery => "grocery",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "barcode" => ItemSource::Barcode,
            "photo" => ItemSource::Photo,
            "grocery" => ItemSource::Grocery,
            _ => ItemSource::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UrgencyTier {
    Expired,
    Critical, // 0..=1 days
    Soon,     // 2..=3 days
    Upcoming, // 4..=5 days
    Fresh,    // 6+ days
}

impl UrgencyTier {
    pub fn from_days_left(days_left: i64) -> Self {
        if days_left < 0 {
            UrgencyTier::Expired
        } else if days_left <= 1 {
            UrgencyTier::Critical
        } else if days_left <= 3 {
            UrgencyTier::Soon
        } else if days_left <= 5 {
            UrgencyTier::Upcoming
        } else {
            UrgencyTier::Fresh
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UrgencyTier::Expired => "Expired",
            UrgencyTier::Critical => "Use Now",
            UrgencyTier::Soon => "Soon",
            UrgencyTier::Upcoming => "Upcoming",
            UrgencyTier::Fresh => "Fresh",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
            UrgencyTier::Expired => "urgency-expired",
            UrgencyTier::Critical => "urgency-critical",
            UrgencyTier::Soon => "urgency-soon",
            UrgencyTier::Upcoming => "urgency-upcoming",
            UrgencyTier::Fresh => "urgency-fresh",
        }
    }
}

impl fmt::Display for UrgencyTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemStatus {
    Active,
    Consumed,
    Wasted,
}

impl ItemStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ItemStatus::Active => "active",
            ItemStatus::Consumed => "consumed",
            ItemStatus::Wasted => "wasted",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "consumed" => ItemStatus::Consumed,
            "wasted" => ItemStatus::Wasted,
            _ => ItemStatus::Active,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FridgeItem {
    pub id: String,
    pub name: String,
    pub canonical_name: String,
    pub brand: Option<String>,
    pub barcode: Option<String>,
    pub category: ItemCategory,
    pub zone: FridgeZone,
    pub quantity: f32,
    pub unit: String,
    pub added_on: NaiveDate,
    pub expires_on: NaiveDate,
    pub opened_on: Option<NaiveDate>,
    pub source: ItemSource,
    pub notes: String,
    pub status: ItemStatus,
    pub is_demo: bool,
}

impl FridgeItem {
    pub fn new(
        name: impl Into<String>,
        category: ItemCategory,
        zone: FridgeZone,
        quantity: f32,
        unit: impl Into<String>,
        added_on: NaiveDate,
        expires_on: NaiveDate,
        source: ItemSource,
    ) -> Self {
        let name = name.into().trim().to_string();
        let canonical_name = crate::domain::canonicalize_ingredient(&name);
        Self {
            id: Uuid::new_v4().to_string(),
            name,
            canonical_name,
            brand: None,
            barcode: None,
            category,
            zone,
            quantity: quantity.max(0.1),
            unit: unit.into(),
            added_on,
            expires_on,
            opened_on: None,
            source,
            notes: String::new(),
            status: ItemStatus::Active,
            is_demo: false,
        }
    }

    pub fn days_left(&self, today: NaiveDate) -> i64 {
        (self.expires_on - today).num_days()
    }

    pub fn urgency(&self, today: NaiveDate) -> UrgencyTier {
        UrgencyTier::from_days_left(self.days_left(today))
    }

    /// 0.0 (expired / empty) to 1.0 (freshly stocked).
    pub fn shelf_life_ratio(&self, today: NaiveDate) -> f32 {
        let total = (self.expires_on - self.added_on).num_days().max(1) as f32;
        let left = (self.expires_on - today).num_days().max(0) as f32;
        (left / total).clamp(0.0, 1.0)
    }

    pub fn relative_expiry_label(&self, today: NaiveDate) -> String {
        let d = self.days_left(today);
        if d < -1 {
            format!("Expired {}d ago", -d)
        } else if d == -1 {
            "Expired yesterday".to_string()
        } else if d == 0 {
            "Expires today".to_string()
        } else if d == 1 {
            "1 day left".to_string()
        } else {
            format!("{d} days left")
        }
    }

    pub fn quantity_label(&self) -> String {
        if (self.quantity - self.quantity.round()).abs() < 0.05 {
            format!("{} {}", self.quantity.round() as i32, self.unit)
        } else {
            format!("{:.1} {}", self.quantity, self.unit)
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WasteStats {
    pub consumed_count: u32,
    pub wasted_count: u32,
    pub active_count: u32,
    pub expiring_soon_count: u32,
    pub expired_count: u32,
}

impl WasteStats {
    pub fn save_rate_pct(&self) -> u32 {
        let total = self.consumed_count + self.wasted_count;
        if total == 0 {
            100
        } else {
            ((self.consumed_count as f32 / total as f32) * 100.0).round() as u32
        }
    }
}
