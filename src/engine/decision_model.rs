use crate::domain::{
    DecisionModelWeights, FridgeItem, MatchedIngredient, Recipe, RecipeIngredient, RecipeOrigin,
    RecipeRecommendation, ScoreBreakdown, ingredients_match,
};
use chrono::NaiveDate;
use std::collections::{HashMap, HashSet};

/// Learned taste profile distilled from the user's known recipes.
#[derive(Debug, Default)]
struct TasteProfile {
    cuisine_freq: HashMap<String, f32>,
    tag_freq: HashMap<String, f32>,
    ingredient_freq: HashMap<String, f32>,
    avg_prep_minutes: f32,
}

impl TasteProfile {
    fn from_known_recipes(recipes: &[Recipe]) -> Self {
        let mut p = Self::default();
        let known: Vec<&Recipe> = recipes
            .iter()
            .filter(|r| r.origin == RecipeOrigin::Known || r.favorite)
            .collect();
        if known.is_empty() {
            p.avg_prep_minutes = 20.0;
            return p;
        }
        let inv = 1.0 / known.len() as f32;
        let mut total_mins = 0.0f32;
        for r in &known {
            let boost = 1.0 + (r.times_cooked as f32 * 0.25).min(1.5);
            *p.cuisine_freq
                .entry(r.cuisine.to_ascii_lowercase())
                .or_insert(0.0) += inv * boost;
            for t in &r.tags {
                *p.tag_freq.entry(t.to_ascii_lowercase()).or_insert(0.0) += inv * boost;
            }
            for ing in &r.ingredients {
                *p.ingredient_freq
                    .entry(ing.canonical_name.clone())
                    .or_insert(0.0) += inv;
            }
            total_mins += r.prep_minutes as f32;
        }
        p.avg_prep_minutes = (total_mins * inv).clamp(10.0, 45.0);
        p
    }

    fn affinity_for(&self, recipe: &Recipe, weights: &DecisionModelWeights) -> f32 {
        let cuisine_key = recipe.cuisine.to_ascii_lowercase();
        let mut score = self
            .cuisine_freq
            .get(&cuisine_key)
            .copied()
            .unwrap_or(0.0)
            .min(1.0)
            * 0.35;

        if !recipe.tags.is_empty() {
            let tag_sum: f32 = recipe
                .tags
                .iter()
                .map(|t| {
                    let k = t.to_ascii_lowercase();
                    self.tag_freq.get(&k).copied().unwrap_or(0.0).min(1.0)
                        + weights.tag_bias.get(&k).copied().unwrap_or(0.0).max(0.0)
                })
                .sum();
            score += (tag_sum / recipe.tags.len() as f32).min(1.0) * 0.30;
        }

        if !recipe.ingredients.is_empty() {
            let ing_sum: f32 = recipe
                .ingredients
                .iter()
                .map(|i| {
                    self.ingredient_freq
                        .get(&i.canonical_name)
                        .copied()
                        .unwrap_or(0.0)
                        .min(1.0)
                })
                .sum();
            score += (ing_sum / recipe.ingredients.len() as f32).min(1.0) * 0.35;
        }

        // Apply online feedback biases.
        score += weights
            .cuisine_bias
            .get(&cuisine_key)
            .copied()
            .unwrap_or(0.0);
        score += weights
            .recipe_bias
            .get(&recipe.id)
            .copied()
            .unwrap_or(0.0)
            * 0.45;

        score.clamp(0.0, 1.0)
    }
}

/// Scores and ranks all candidate recipes (known, discovery, and optional composed rescue meals)
/// using a transparent multi-criteria utility decision model.
pub fn rank_recipes(
    fridge: &[FridgeItem],
    recipes: &[Recipe],
    weights: &DecisionModelWeights,
    today: NaiveDate,
) -> Vec<RecipeRecommendation> {
    let profile = TasteProfile::from_known_recipes(recipes);

    // Precompute candidate matches + missing counts so we can award synergy bonus
    // when a missing ingredient unlocks multiple recipes that rescue expiring items.
    struct Draft<'a> {
        recipe: &'a Recipe,
        matched: Vec<MatchedIngredient>,
        missing_req: Vec<RecipeIngredient>,
    }

    let mut drafts: Vec<Draft<'_>> = Vec::with_capacity(recipes.len());
    let mut missing_unlock_freq: HashMap<String, u32> = HashMap::new();

    for recipe in recipes {
        let mut matched = Vec::new();
        let mut missing_req = Vec::new();
        let mut used_fridge: HashSet<&str> = HashSet::new();

        for ri in &recipe.ingredients {
            // Prefer the most urgent matching fridge item first!
            let best_match = fridge
                .iter()
                .filter(|fi| {
                    fi.days_left(today) >= 0
                        && ingredients_match(&fi.canonical_name, &ri.canonical_name)
                })
                .min_by_key(|fi| (used_fridge.contains(fi.id.as_str()), fi.days_left(today)));

            if let Some(fi) = best_match {
                used_fridge.insert(fi.id.as_str());
                matched.push(MatchedIngredient {
                    ingredient_name: ri.name.clone(),
                    fridge_item_id: fi.id.clone(),
                    fridge_item_name: fi.name.clone(),
                    days_left: fi.days_left(today),
                });
            } else if !ri.optional {
                *missing_unlock_freq
                    .entry(ri.canonical_name.clone())
                    .or_insert(0) += 1;
                missing_req.push(ri.clone());
            }
        }

        drafts.push(Draft {
            recipe,
            matched,
            missing_req,
        });
    }

    let mut recs = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let req_count = draft
            .recipe
            .ingredients
            .iter()
            .filter(|i| !i.optional)
            .count()
            .max(1) as f32;
        let matched_req = draft
            .recipe
            .ingredients
            .iter()
            .filter(|i| {
                !i.optional && draft.matched.iter().any(|m| m.ingredient_name == i.name)
            })
            .count() as f32;

        // 1. Coverage score: proportion of required ingredients on hand.
        let coverage_raw = (matched_req / req_count).clamp(0.0, 1.0);

        // 2. Urgency rescue score: exponential decay rewarding soonest-expiring matches.
        let mut rescue_sum = 0.0f32;
        let mut urgent_names: Vec<String> = Vec::new();
        for m in &draft.matched {
            let d = m.days_left.max(0) as f32;
            let urgency_w = (-d / 3.2).exp();
            rescue_sum += urgency_w;
            if m.days_left <= 3 {
                urgent_names.push(format!("{} ({}d)", m.fridge_item_name, m.days_left));
            }
        }
        let urgency_raw = (1.0 - (-rescue_sum * 0.72).exp()).clamp(0.0, 1.0);

        // 3. Taste affinity learned from known recipes + feedback.
        let taste_raw = profile.affinity_for(draft.recipe, weights);

        // 4. Discovery bonus modulated by the user's exploration slider.
        let discovery_raw = match draft.recipe.origin {
            RecipeOrigin::Known => 0.15 * (1.0 - weights.exploration),
            RecipeOrigin::Discovery => 0.85 * weights.exploration,
            RecipeOrigin::Composed => 0.95 * weights.exploration,
        };

        // 5. Quick meal bonus relative to user's usual cooking time.
        let quick_raw = if draft.recipe.prep_minutes <= profile.avg_prep_minutes as u32 {
            1.0
        } else {
            (profile.avg_prep_minutes / draft.recipe.prep_minutes.max(1) as f32).clamp(0.2, 0.9)
        };

        // 6. Missing ingredient penalty, softened if missing items unlock multiple recipes.
        let missing_raw = (draft.missing_req.len() as f32 / req_count).clamp(0.0, 1.0);
        let max_shared = draft
            .missing_req
            .iter()
            .map(|mi| missing_unlock_freq.get(&mi.canonical_name).copied().unwrap_or(1))
            .max()
            .unwrap_or(0);
        let synergy_bonus = if max_shared >= 2 && !draft.missing_req.is_empty() {
            ((max_shared - 1) as f32 * 0.03).min(0.08)
        } else {
            0.0
        };

        let urgency_rescue = weights.urgency_rescue * urgency_raw;
        let coverage = weights.coverage * coverage_raw;
        let taste_affinity = weights.taste_affinity * taste_raw;
        let discovery_bonus = weights.discovery_bonus * discovery_raw;
        let quick_meal_bonus = weights.quick_meal_bonus * quick_raw;
        let missing_penalty = weights.missing_penalty * missing_raw;

        // Weighted total normalized neatly into [0.0, 1.0].
        let total = (urgency_rescue
            + coverage
            + taste_affinity
            + discovery_bonus
            + quick_meal_bonus
            + synergy_bonus
            - missing_penalty
            + 0.10)
            .clamp(0.05, 0.99);

        let mut reasons = Vec::new();
        if !urgent_names.is_empty() {
            let preview: Vec<String> = urgent_names.iter().take(2).cloned().collect();
            reasons.push(format!("Rescues {}", preview.join(" & ")));
        }
        let cov_pct = (coverage_raw * 100.0).round() as u32;
        if cov_pct == 100 {
            reasons.push("Ready to cook now".to_string());
        } else {
            reasons.push(format!(
                "{cov_pct}% on hand ({} missing)",
                draft.missing_req.len()
            ));
        }
        if draft.recipe.origin == RecipeOrigin::Known {
            reasons.push("From your favorites".to_string());
        } else if taste_raw >= 0.45 {
            reasons.push(format!(
                "New {} idea matching your taste",
                draft.recipe.cuisine
            ));
        } else if draft.recipe.origin == RecipeOrigin::Composed {
            reasons.push("Custom rescue meal from expiring items".to_string());
        }
        if max_shared >= 2 && draft.missing_req.len() <= 2 {
            reasons.push(format!("Shared grocery unlocks {max_shared} recipes"));
        }

        recs.push(RecipeRecommendation {
            recipe: draft.recipe.clone(),
            breakdown: ScoreBreakdown {
                total,
                urgency_rescue,
                coverage,
                taste_affinity,
                discovery_bonus,
                quick_meal_bonus,
                missing_penalty,
                synergy_bonus,
            },
            matched: draft.matched,
            missing: draft.missing_req,
            reasons,
        });
    }

    recs.sort_by(|a, b| b.breakdown.total.total_cmp(&a.breakdown.total));
    recs
}

/// Dynamically composes a novel "Fridge Rescue" meal out of the user's most urgent
/// items so suggestions are never limited to a static recipe list.
pub fn compose_rescue_recipe(fridge: &[FridgeItem], today: NaiveDate) -> Option<Recipe> {
    let mut urgent: Vec<&FridgeItem> = fridge
        .iter()
        .filter(|i| i.days_left(today) >= 0 && i.days_left(today) <= 6)
        .collect();
    urgent.sort_by_key(|i| i.days_left(today));
    if urgent.len() < 2 {
        return None;
    }

    let picked: Vec<&FridgeItem> = urgent.into_iter().take(4).collect();
    let has_eggs = picked.iter().any(|i| i.canonical_name == "egg");
    let has_pasta = picked.iter().any(|i| i.canonical_name == "pasta");
    let has_bread = picked.iter().any(|i| i.canonical_name == "bread");
    let has_rice = picked.iter().any(|i| i.canonical_name == "rice");

    let (format_name, cuisine, prep, step_template) = if has_eggs {
        (
            "Skillet Frittata",
            "Mediterranean",
            18,
            "Saute chopped ingredients in olive oil, pour whisked eggs over top, cover until set.",
        )
    } else if has_pasta {
        (
            "One-Pot Pan Pasta",
            "Italian",
            20,
            "Boil pasta while gently sautéing remaining items with garlic; toss together with pasta water.",
        )
    } else if has_bread {
        (
            "Loaded Kitchen Tartine",
            "Cafe",
            12,
            "Toast bread until crisp, saute tender veggies briefly, and pile everything warm on top.",
        )
    } else if has_rice {
        (
            "Weeknight Rescue Rice Bowl",
            "Asian",
            18,
            "Stir-fry produce and proteins on high heat, season with soy sauce or lemon, serve over rice.",
        )
    } else {
        (
            "Warm Sheet-Pan Bowl",
            "Fusion",
            22,
            "Toss chopped ingredients with olive oil, salt, and garlic; roast at 200°C until caramelized.",
        )
    };

    let lead_names: Vec<&str> = picked.iter().take(2).map(|i| i.name.as_str()).collect();
    let title = format!("{} {}", lead_names.join(" & "), format_name);

    let mut ingredients: Vec<RecipeIngredient> = picked
        .iter()
        .map(|i| RecipeIngredient::req(&i.name, &i.quantity_label(), i.category.aisle_name()))
        .collect();
    ingredients.push(RecipeIngredient::opt(
        "Olive Oil",
        "1 tbsp",
        "Condiments & Oils",
    ));
    ingredients.push(RecipeIngredient::opt("Garlic", "1 clove", "Produce"));

    let steps = vec![
        format!(
            "Prep {} into bite-sized pieces so everything cooks evenly.",
            picked
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        step_template.to_string(),
        "Taste and brighten with salt, pepper, and a squeeze of citrus or drizzle of oil.".into(),
    ];

    Some(Recipe::new(
        title,
        cuisine,
        prep,
        2,
        vec!["rescue".into(), "quick".into(), "custom".into()],
        ingredients,
        steps,
        RecipeOrigin::Composed,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{FeedbackAction, FridgeZone, ItemCategory, ItemSource};
    use chrono::Duration;

    #[test]
    fn decision_model_prioritizes_urgent_rescue_and_learns_feedback() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let fridge = vec![
            FridgeItem::new(
                "Baby Spinach",
                ItemCategory::Produce,
                FridgeZone::Crisper,
                1.0,
                "bag",
                today - Duration::days(4),
                today + Duration::days(1),
                ItemSource::Manual,
            ),
            FridgeItem::new(
                "Cremini Mushrooms",
                ItemCategory::Produce,
                FridgeZone::Crisper,
                200.0,
                "g",
                today - Duration::days(3),
                today + Duration::days(1),
                ItemSource::Manual,
            ),
            FridgeItem::new(
                "Free Range Eggs",
                ItemCategory::Eggs,
                FridgeZone::TopShelf,
                6.0,
                "pcs",
                today,
                today + Duration::days(14),
                ItemSource::Barcode,
            ),
        ];
        let mut recipes = crate::storage::seed::starter_known_recipes();
        recipes.extend(crate::storage::seed::discovery_catalog_recipes());

        let mut weights = DecisionModelWeights::default();
        let ranked = rank_recipes(&fridge, &recipes, &weights, today);
        assert_eq!(ranked[0].recipe.title, "Garlic Spinach & Mushroom Omelette");
        assert!(ranked[0].coverage_pct() == 100);
        assert!(!ranked[0].reasons.is_empty());

        // Feedback updates weights monotonically.
        let before = weights.exploration;
        let discovery = recipes
            .iter()
            .find(|r| r.origin == RecipeOrigin::Discovery)
            .unwrap()
            .clone();
        weights.apply_feedback(&discovery, FeedbackAction::Cooked);
        assert!(weights.exploration > before);
        assert_eq!(weights.feedback_events, 1);
    }

    #[test]
    fn composes_rescue_recipe_from_expiring_items() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let fridge = crate::storage::seed::demo_fridge_items(today);
        let rescue = compose_rescue_recipe(&fridge, today).expect("should compose rescue meal");
        assert_eq!(rescue.origin, RecipeOrigin::Composed);
        assert!(!rescue.ingredients.is_empty());
    }
}
