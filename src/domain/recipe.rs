use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecipeIngredient {
    pub name: String,
    pub canonical_name: String,
    pub amount: String,
    pub optional: bool,
    pub aisle: String,
}

impl RecipeIngredient {
    pub fn new(
        name: impl Into<String>,
        amount: impl Into<String>,
        optional: bool,
        aisle: impl Into<String>,
    ) -> Self {
        let name = name.into();
        let canonical_name = crate::domain::canonicalize_ingredient(&name);
        Self {
            name,
            canonical_name,
            amount: amount.into(),
            optional,
            aisle: aisle.into(),
        }
    }

    pub fn req(name: &str, amount: &str, aisle: &str) -> Self {
        Self::new(name, amount, false, aisle)
    }

    pub fn opt(name: &str, amount: &str, aisle: &str) -> Self {
        Self::new(name, amount, true, aisle)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecipeOrigin {
    /// Provided by the user (or starter "recipes I usually cook").
    Known,
    /// Built-in discovery catalog outside the user's known list.
    Discovery,
    /// Dynamically composed on the fly from expiring fridge ingredients.
    Composed,
}

impl RecipeOrigin {
    pub fn label(self) -> &'static str {
        match self {
            RecipeOrigin::Known => "Your Recipe",
            RecipeOrigin::Discovery => "Discovery",
            RecipeOrigin::Composed => "Rescue Idea",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            RecipeOrigin::Known => "known",
            RecipeOrigin::Discovery => "discovery",
            RecipeOrigin::Composed => "composed",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "known" => RecipeOrigin::Known,
            "composed" => RecipeOrigin::Composed,
            _ => RecipeOrigin::Discovery,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    pub id: String,
    pub title: String,
    pub cuisine: String,
    pub prep_minutes: u32,
    pub servings: u32,
    pub tags: Vec<String>,
    pub ingredients: Vec<RecipeIngredient>,
    pub steps: Vec<String>,
    pub origin: RecipeOrigin,
    pub favorite: bool,
    pub times_cooked: u32,
}

impl Recipe {
    pub fn new(
        title: impl Into<String>,
        cuisine: impl Into<String>,
        prep_minutes: u32,
        servings: u32,
        tags: Vec<String>,
        ingredients: Vec<RecipeIngredient>,
        steps: Vec<String>,
        origin: RecipeOrigin,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            cuisine: cuisine.into(),
            prep_minutes,
            servings,
            tags,
            ingredients,
            steps,
            origin,
            favorite: origin == RecipeOrigin::Known,
            times_cooked: 0,
        }
    }

    pub fn required_ingredients(&self) -> impl Iterator<Item = &RecipeIngredient> {
        self.ingredients.iter().filter(|i| !i.optional)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedbackAction {
    Cooked,
    Liked,
    Skipped,
    SavedToKnown,
}

impl FeedbackAction {
    pub fn as_str(self) -> &'static str {
        match self {
            FeedbackAction::Cooked => "cooked",
            FeedbackAction::Liked => "liked",
            FeedbackAction::Skipped => "skipped",
            FeedbackAction::SavedToKnown => "saved",
        }
    }

    pub fn reward(self) -> f32 {
        match self {
            FeedbackAction::Cooked => 1.0,
            FeedbackAction::Liked => 0.75,
            FeedbackAction::SavedToKnown => 0.9,
            FeedbackAction::Skipped => -0.45,
        }
    }
}

/// Tunable linear utility weights + learned taste profile for the decision model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionModelWeights {
    pub urgency_rescue: f32,
    pub coverage: f32,
    pub taste_affinity: f32,
    pub discovery_bonus: f32,
    pub quick_meal_bonus: f32,
    pub missing_penalty: f32,
    /// User-controlled exploration slider: 0.0 (stick to known) .. 1.0 (explore boldly)
    pub exploration: f32,
    /// Learned cuisine preference boosts updated online from feedback
    pub cuisine_bias: HashMap<String, f32>,
    /// Learned tag preference boosts updated online from feedback
    pub tag_bias: HashMap<String, f32>,
    /// Per-recipe reward EMA (-1.0 .. 1.5)
    pub recipe_bias: HashMap<String, f32>,
    pub feedback_events: u32,
}

impl Default for DecisionModelWeights {
    fn default() -> Self {
        Self {
            urgency_rescue: 0.38,
            coverage: 0.28,
            taste_affinity: 0.18,
            discovery_bonus: 0.12,
            quick_meal_bonus: 0.06,
            missing_penalty: 0.16,
            exploration: 0.5,
            cuisine_bias: HashMap::new(),
            tag_bias: HashMap::new(),
            recipe_bias: HashMap::new(),
            feedback_events: 0,
        }
    }
}

impl DecisionModelWeights {
    /// Lightweight online perceptron/EMA update driven by user feedback.
    pub fn apply_feedback(&mut self, recipe: &Recipe, action: FeedbackAction) {
        let lr = 0.12;
        let reward = action.reward();

        let rb = self.recipe_bias.entry(recipe.id.clone()).or_insert(0.0);
        *rb = (*rb + lr * reward).clamp(-1.0, 1.2);

        let cuisine_key = recipe.cuisine.to_ascii_lowercase();
        let cb = self.cuisine_bias.entry(cuisine_key).or_insert(0.0);
        *cb = (*cb + lr * 0.7 * reward).clamp(-0.6, 0.9);

        for tag in &recipe.tags {
            let tk = tag.to_ascii_lowercase();
            let tb = self.tag_bias.entry(tk).or_insert(0.0);
            *tb = (*tb + lr * 0.4 * reward).clamp(-0.5, 0.8);
        }

        // Gentle adaptation of global discovery vs familiarity preference.
        if recipe.origin != RecipeOrigin::Known {
            if reward > 0.0 {
                self.exploration = (self.exploration + 0.03).clamp(0.1, 0.95);
            } else {
                self.exploration = (self.exploration - 0.03).clamp(0.1, 0.95);
            }
        }
        self.feedback_events += 1;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreBreakdown {
    pub total: f32,
    pub urgency_rescue: f32,
    pub coverage: f32,
    pub taste_affinity: f32,
    pub discovery_bonus: f32,
    pub quick_meal_bonus: f32,
    pub missing_penalty: f32,
    pub synergy_bonus: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchedIngredient {
    pub ingredient_name: String,
    pub fridge_item_id: String,
    pub fridge_item_name: String,
    pub days_left: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecipeRecommendation {
    pub recipe: Recipe,
    pub breakdown: ScoreBreakdown,
    pub matched: Vec<MatchedIngredient>,
    pub missing: Vec<RecipeIngredient>,
    pub reasons: Vec<String>,
}

impl RecipeRecommendation {
    pub fn coverage_pct(&self) -> u32 {
        let req = self.recipe.ingredients.iter().filter(|i| !i.optional).count();
        if req == 0 {
            return 100;
        }
        let matched_req = self
            .matched
            .iter()
            .filter(|m| {
                self.recipe
                    .ingredients
                    .iter()
                    .any(|ri| !ri.optional && ri.name == m.ingredient_name)
            })
            .count();
        ((matched_req as f32 / req as f32) * 100.0).round().clamp(0.0, 100.0) as u32
    }

    pub fn match_pct(&self) -> u32 {
        (self.breakdown.total * 100.0).round().clamp(0.0, 100.0) as u32
    }
}
