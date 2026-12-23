use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroceryItem {
    pub id: String,
    pub name: String,
    pub canonical_name: String,
    pub aisle: String,
    pub quantity: String,
    pub checked: bool,
    pub reason: String,
    pub unlocked_recipes: Vec<String>,
    pub rescues_items: Vec<String>,
    pub auto_suggested: bool,
}

impl GroceryItem {
    pub fn new(
        name: impl Into<String>,
        aisle: impl Into<String>,
        quantity: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        let name = name.into();
        let canonical_name = crate::domain::canonicalize_ingredient(&name);
        Self {
            id: Uuid::new_v4().to_string(),
            name,
            canonical_name,
            aisle: aisle.into(),
            quantity: quantity.into(),
            checked: false,
            reason: reason.into(),
            unlocked_recipes: Vec::new(),
            rescues_items: Vec::new(),
            auto_suggested: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrocerySuggestion {
    pub name: String,
    pub canonical_name: String,
    pub aisle: String,
    pub amount_hint: String,
    pub unlock_score: f32,
    pub unlocked_recipes: Vec<String>,
    pub rescues_items: Vec<String>,
}
