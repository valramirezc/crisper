use crate::domain::{
    FeedbackAction, GroceryItem, Recipe, RecipeIngredient, RecipeOrigin, RecipeRecommendation,
};
use crate::ui::app::use_app_state;
use crate::ui::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RecipeTab {
    Suggested,
    Known,
    AddNew,
}

#[component]
pub fn RecipesView() -> Element {
    let mut state = use_app_state();
    let mut subtab = use_signal(|| RecipeTab::Suggested);
    let mut expanded_id = use_signal(|| Option::<String>::None);

    // Add-known-recipe form signals
    let mut title = use_signal(String::new);
    let mut cuisine = use_signal(|| "Home Cooking".to_string());
    let mut prep_mins = use_signal(|| "20".to_string());
    let mut tags_input = use_signal(|| "quick, weeknight".to_string());
    let mut ings_input = use_signal(String::new);
    let mut steps_input = use_signal(String::new);

    let recs = state.recommendations.read().clone();
    let known: Vec<Recipe> = state
        .recipes
        .read()
        .iter()
        .filter(|r| r.origin == RecipeOrigin::Known)
        .cloned()
        .collect();
    let weights = state.model_weights.read().clone();
    let active_sub = *subtab.read();
    let explore_pct = (weights.exploration * 100.0).round() as u32;

    rsx! {
        div { class: "seg-tabs",
            button {
                class: if active_sub == RecipeTab::Suggested { "seg-tab seg-tab-active" } else { "seg-tab" },
                onclick: move |_| subtab.set(RecipeTab::Suggested),
                "Suggested ({recs.len()})"
            }
            button {
                class: if active_sub == RecipeTab::Known { "seg-tab seg-tab-active" } else { "seg-tab" },
                onclick: move |_| subtab.set(RecipeTab::Known),
                "My Recipes ({known.len()})"
            }
            button {
                class: if active_sub == RecipeTab::AddNew { "seg-tab seg-tab-active" } else { "seg-tab" },
                onclick: move |_| subtab.set(RecipeTab::AddNew),
                "+ Add Known"
            }
        }

        match active_sub {
            RecipeTab::Suggested => rsx! {
                div { class: "card",
                    div { class: "section-header",
                        div {
                            div { class: "section-title", "Decision Model Ranking" }
                            div { class: "muted",
                                "Balances expiring-item rescue, fridge coverage, learned taste, & discovery ({explore_pct}%). {weights.feedback_events} feedback updates."
                            }
                        }
                    }
                    div { class: "pill-row",
                        button {
                            class: if weights.exploration < 0.35 { "pill pill-active" } else { "pill" },
                            onclick: move |_| {
                                let mut w = state.model_weights.read().clone();
                                w.exploration = 0.2;
                                state.save_model_weights(w);
                            },
                            "Mostly Familiar"
                        }
                        button {
                            class: if (0.35..=0.65).contains(&weights.exploration) { "pill pill-active" } else { "pill" },
                            onclick: move |_| {
                                let mut w = state.model_weights.read().clone();
                                w.exploration = 0.5;
                                state.save_model_weights(w);
                            },
                            "Balanced"
                        }
                        button {
                            class: if weights.exploration > 0.65 { "pill pill-active" } else { "pill" },
                            onclick: move |_| {
                                let mut w = state.model_weights.read().clone();
                                w.exploration = 0.85;
                                state.save_model_weights(w);
                            },
                            "Explore New"
                        }
                    }
                }

                for rec in recs {
                    RecipeRecCard {
                        key: "{rec.recipe.id}",
                        rec: rec.clone(),
                        expanded: expanded_id.read().as_deref() == Some(rec.recipe.id.as_str()),
                        on_toggle: {
                            let id = rec.recipe.id.clone();
                            move |_| {
                                if expanded_id.read().as_deref() == Some(id.as_str()) {
                                    expanded_id.set(None);
                                } else {
                                    expanded_id.set(Some(id.clone()));
                                }
                            }
                        },
                        on_feedback: move |(recipe, action): (Recipe, FeedbackAction)| {
                            state.apply_recipe_feedback(&recipe, action);
                        },
                        on_add_missing: move |missing: RecipeIngredient| {
                            let g = GroceryItem::new(
                                missing.name,
                                missing.aisle,
                                missing.amount,
                                "For suggested recipe",
                            );
                            state.add_grocery(g);
                        },
                    }
                }
            },
            RecipeTab::Known => rsx! {
                div { class: "card",
                    div { class: "section-title", "Recipes You Already Know" }
                    div { class: "muted", "The decision model learns your preferred cuisines, tags, ingredients, and prep times from this list — without restricting suggestions to it." }
                }
                for r in known {
                    div { class: "card", key: "{r.id}",
                        div { class: "item-top",
                            div {
                                div { class: "item-name", "{r.title}" }
                                div { class: "muted", "{r.cuisine} · {r.prep_minutes} min · cooked {r.times_cooked}x" }
                            }
                            button {
                                class: "btn btn-danger btn-sm",
                                onclick: {
                                    let id = r.id.clone();
                                    move |_| state.delete_recipe(&id)
                                },
                                "Remove"
                            }
                        }
                        div { class: "reason-list",
                            for ing in r.ingredients {
                                span { class: "reason-chip", "{ing.name} ({ing.amount})" }
                            }
                        }
                    }
                }
            },
            RecipeTab::AddNew => rsx! {
                div { class: "card",
                    div { class: "section-title", "Add a Recipe You Love" }
                    div { class: "muted", "One ingredient per line (e.g. `Eggs, 3 pcs` or `Spinach`). Used immediately to personalize recommendations." }
                    div { class: "form-row",
                        div { class: "field-col",
                            label { class: "field-label", "Title *" }
                            input {
                                class: "input",
                                r#type: "text",
                                placeholder: "e.g. Weeknight Pesto Pasta",
                                value: "{title}",
                                oninput: move |e| title.set(e.value()),
                            }
                        }
                        div { class: "field-col",
                            label { class: "field-label", "Cuisine" }
                            input {
                                class: "input",
                                r#type: "text",
                                value: "{cuisine}",
                                oninput: move |e| cuisine.set(e.value()),
                            }
                        }
                    }
                    div { class: "form-row",
                        div { class: "field-col",
                            label { class: "field-label", "Prep Minutes" }
                            input {
                                class: "input",
                                r#type: "text",
                                value: "{prep_mins}",
                                oninput: move |e| prep_mins.set(e.value()),
                            }
                        }
                        div { class: "field-col",
                            label { class: "field-label", "Tags (comma-separated)" }
                            input {
                                class: "input",
                                r#type: "text",
                                value: "{tags_input}",
                                oninput: move |e| tags_input.set(e.value()),
                            }
                        }
                    }
                    div { class: "field-col",
                        label { class: "field-label", "Ingredients (one per line: Name, amount)" }
                        textarea {
                            class: "input",
                            rows: "4",
                            placeholder: "Pasta, 200 g\nSpinach, 2 handfuls\nGarlic, 2 cloves",
                            value: "{ings_input}",
                            oninput: move |e| ings_input.set(e.value()),
                        }
                    }
                    div { class: "field-col",
                        label { class: "field-label", "Steps (one per line)" }
                        textarea {
                            class: "input",
                            rows: "3",
                            placeholder: "Boil pasta until al dente.\nToss with garlic and wilted spinach.",
                            value: "{steps_input}",
                            oninput: move |e| steps_input.set(e.value()),
                        }
                    }
                    button {
                        class: "btn btn-primary",
                        onclick: move |_| {
                            let clean_title = title.read().trim().to_string();
                            if clean_title.is_empty() {
                                state.notify("Please enter a recipe title");
                                return;
                            }
                            let mins = prep_mins.read().trim().parse::<u32>().unwrap_or(20).max(1);
                            let tags: Vec<String> = tags_input
                                .read()
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            let ingredients: Vec<RecipeIngredient> = ings_input
                                .read()
                                .lines()
                                .filter_map(|line| {
                                    let trimmed = line.trim();
                                    if trimmed.is_empty() {
                                        return None;
                                    }
                                    let mut parts = trimmed.splitn(2, ',');
                                    let n = parts.next()?.trim();
                                    let a = parts.next().map(|s| s.trim()).unwrap_or("to taste");
                                    Some(RecipeIngredient::req(n, a, "Produce"))
                                })
                                .collect();
                            let steps: Vec<String> = steps_input
                                .read()
                                .lines()
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            let recipe = Recipe::new(
                                clean_title,
                                cuisine.read().trim(),
                                mins,
                                2,
                                tags,
                                ingredients,
                                steps,
                                RecipeOrigin::Known,
                            );
                            state.save_recipe(recipe);
                            title.set(String::new());
                            ings_input.set(String::new());
                            steps_input.set(String::new());
                            subtab.set(RecipeTab::Suggested);
                        },
                        "Save to My Recipes"
                    }
                }
            },
        }
    }
}

#[component]
fn RecipeRecCard(
    rec: RecipeRecommendation,
    expanded: bool,
    on_toggle: EventHandler<()>,
    on_feedback: EventHandler<(Recipe, FeedbackAction)>,
    on_add_missing: EventHandler<RecipeIngredient>,
) -> Element {
    let match_pct = rec.match_pct();
    let cov_pct = rec.coverage_pct();
    let origin_cls = match rec.recipe.origin {
        RecipeOrigin::Known => "badge urgency-fresh",
        RecipeOrigin::Discovery => "badge urgency-upcoming",
        RecipeOrigin::Composed => "badge urgency-soon",
    };

    rsx! {
        div { class: "card",
            div { class: "item-top",
                div {
                    div { class: "item-name", "{rec.recipe.title}" }
                    div { class: "item-meta",
                        span { class: "{origin_cls}", "{rec.recipe.origin.label()}" }
                        span { "{rec.recipe.cuisine} · {rec.recipe.prep_minutes} min" }
                        span { "· {cov_pct}% in fridge" }
                    }
                }
                span { class: "badge urgency-fresh", "Score {match_pct}" }
            }

            div { class: "reason-list",
                for reason in rec.reasons.iter() {
                    span { class: "reason-chip", "{reason}" }
                }
            }

            if !rec.missing.is_empty() {
                div { class: "item-meta",
                    span { style: "font-weight: 700; color: #9A5800;", "Buy to unlock:" }
                    for mi in rec.missing.iter() {
                        button {
                            class: "pill",
                            onclick: {
                                let mi = mi.clone();
                                move |_| on_add_missing.call(mi.clone())
                            },
                            "+ {mi.name}"
                        }
                    }
                }
            }

            div { class: "item-actions",
                button {
                    class: "btn btn-primary btn-sm",
                    onclick: {
                        let r = rec.recipe.clone();
                        move |_| on_feedback.call((r.clone(), FeedbackAction::Cooked))
                    },
                    "Cooked It"
                }
                button {
                    class: "btn btn-sm",
                    onclick: {
                        let r = rec.recipe.clone();
                        move |_| on_feedback.call((r.clone(), FeedbackAction::Liked))
                    },
                    "Like"
                }
                if rec.recipe.origin != RecipeOrigin::Known {
                    button {
                        class: "btn btn-sm",
                        onclick: {
                            let r = rec.recipe.clone();
                            move |_| on_feedback.call((r.clone(), FeedbackAction::SavedToKnown))
                        },
                        "Save Recipe"
                    }
                }
                button {
                    class: "btn btn-sm",
                    onclick: {
                        let r = rec.recipe.clone();
                        move |_| on_feedback.call((r.clone(), FeedbackAction::Skipped))
                    },
                    "Skip"
                }
                button {
                    class: "btn btn-sm",
                    onclick: move |_| on_toggle.call(()),
                    if expanded { "Hide Details" } else { "Steps & Score" }
                }
            }

            if expanded {
                div { class: "divider" }
                div { class: "field-label", "Decision Model Breakdown" }
                ScoreBar { label: "Urgency rescue", value: rec.breakdown.urgency_rescue, color: "bar-fill-danger" }
                ScoreBar { label: "Fridge coverage", value: rec.breakdown.coverage, color: "bar-fill-ok" }
                ScoreBar { label: "Taste affinity", value: rec.breakdown.taste_affinity, color: "bar-fill-info" }
                ScoreBar { label: "Discovery", value: rec.breakdown.discovery_bonus, color: "bar-fill-warn" }

                if !rec.recipe.steps.is_empty() {
                    div { class: "field-label", "Cooking Steps" }
                    for (idx, step) in rec.recipe.steps.iter().enumerate() {
                        div { class: "muted", "{idx + 1}. {step}" }
                    }
                }
            }
        }
    }
}

#[component]
fn ScoreBar(label: &'static str, value: f32, color: &'static str) -> Element {
    let pct = (value * 240.0).round().clamp(4.0, 100.0) as u32;
    let pts = (value * 100.0).round() as i32;
    rsx! {
        div { class: "score-row",
            span { class: "score-label", "{label}" }
            div { class: "bar-track", style: "flex: 1;",
                div { class: "{color}", style: "width: {pct}%;" }
            }
            span { class: "score-val", "+{pts}" }
        }
    }
}
