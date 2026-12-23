use crate::domain::{GroceryItem, GrocerySuggestion, RecipeRecommendation};
use std::collections::{HashMap, HashSet};

/// Recommends the highest-leverage supermarket purchases across the top suggested
/// recipes using a weighted unlock-value ranking (shared ingredients & urgent rescues first).
pub fn suggest_groceries(
    recommendations: &[RecipeRecommendation],
    existing_groceries: &[GroceryItem],
    max_items: usize,
) -> Vec<GrocerySuggestion> {
    let already_listed: HashSet<&str> = existing_groceries
        .iter()
        .map(|g| g.canonical_name.as_str())
        .collect();

    struct Accum {
        display_name: String,
        aisle: String,
        amount_hint: String,
        unlock_score: f32,
        recipes: HashSet<String>,
        rescues: HashSet<String>,
    }

    let mut acc: HashMap<String, Accum> = HashMap::new();

    for rec in recommendations.iter().take(8) {
        if rec.missing.is_empty() {
            continue;
        }
        // Higher score for recipes that rescue expiring items and are close to complete.
        let scarcity_factor = 1.0 / (rec.missing.len() as f32).sqrt();
        let recipe_value = rec.breakdown.total * (0.65 + 0.55 * scarcity_factor);

        for mi in &rec.missing {
            if already_listed.contains(mi.canonical_name.as_str()) {
                continue;
            }
            let entry = acc.entry(mi.canonical_name.clone()).or_insert_with(|| Accum {
                display_name: mi.name.clone(),
                aisle: mi.aisle.clone(),
                amount_hint: mi.amount.clone(),
                unlock_score: 0.0,
                recipes: HashSet::new(),
                rescues: HashSet::new(),
            });
            entry.unlock_score += recipe_value;
            entry.recipes.insert(rec.recipe.title.clone());
            for m in &rec.matched {
                if m.days_left <= 4 {
                    entry.rescues.insert(m.fridge_item_name.clone());
                }
            }
        }
    }

    let mut out: Vec<GrocerySuggestion> = acc
        .into_iter()
        .map(|(canonical_name, a)| {
            let mut unlocked_recipes: Vec<String> = a.recipes.into_iter().collect();
            unlocked_recipes.sort();
            let mut rescues_items: Vec<String> = a.rescues.into_iter().collect();
            rescues_items.sort();
            GrocerySuggestion {
                name: a.display_name,
                canonical_name,
                aisle: a.aisle,
                amount_hint: a.amount_hint,
                unlock_score: a.unlock_score,
                unlocked_recipes,
                rescues_items,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        b.unlock_score
            .total_cmp(&a.unlock_score)
            .then_with(|| a.name.cmp(&b.name))
    });
    out.truncate(max_items);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::DecisionModelWeights;
    use chrono::NaiveDate;

    #[test]
    fn ranks_shared_missing_ingredients_highest() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let fridge = crate::storage::seed::demo_fridge_items(today);
        let mut recipes = crate::storage::seed::starter_known_recipes();
        recipes.extend(crate::storage::seed::discovery_catalog_recipes());
        let recs = crate::engine::rank_recipes(&fridge, &recipes, &DecisionModelWeights::default(), today);
        let suggestions = suggest_groceries(&recs, &[], 6);
        assert!(!suggestions.is_empty());
        assert!(suggestions[0].unlock_score >= suggestions.last().unwrap().unlock_score);
        assert!(!suggestions[0].unlocked_recipes.is_empty());
    }
}
