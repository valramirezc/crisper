use crate::domain::GroceryItem;
use crate::ui::app::use_app_state;
use crate::ui::prelude::*;
use std::collections::BTreeMap;

#[component]
pub fn GroceriesView() -> Element {
    let mut state = use_app_state();
    let mut new_name = use_signal(String::new);
    let mut new_qty = use_signal(|| "1".to_string());
    let mut new_aisle = use_signal(|| "Produce".to_string());

    let groceries = state.groceries.read().clone();
    let suggestions = state.grocery_suggestions.read().clone();
    let checked_count = groceries.iter().filter(|g| g.checked).count();

    let mut grouped: BTreeMap<String, Vec<GroceryItem>> = BTreeMap::new();
    for g in &groceries {
        grouped.entry(g.aisle.clone()).or_default().push(g.clone());
    }

    rsx! {
        // Smart Supermarket Suggestions from Decision Model
        div { class: "card",
            div { class: "section-header",
                div {
                    div { class: "section-title", "Smart Picks for Next Trip" }
                    div { class: "muted", "Missing items ranked by how many suggested recipes they unlock and expiring fridge items they rescue." }
                }
            }
            if suggestions.is_empty() {
                div { class: "muted", "Every suggested recipe is stocked or already on your shopping list!" }
            } else {
                for (idx, s) in suggestions.iter().enumerate() {
                    div {
                        key: "{s.canonical_name}",
                        class: if idx + 1 == suggestions.len() { "grocery-row grocery-row-last" } else { "grocery-row" },
                        div { class: "field-col",
                            div { class: "item-name", style: "font-size: 14px;",
                                "{s.name} "
                                span { class: "muted", "({s.amount_hint})" }
                            }
                            div { class: "muted",
                                "{s.aisle} · Unlocks: {s.unlocked_recipes.join(\", \")}"
                            }
                            if !s.rescues_items.is_empty() {
                                div { class: "reason-list",
                                    span { class: "reason-chip", "Helps rescue: {s.rescues_items.join(\", \")}" }
                                }
                            }
                        }
                        button {
                            class: "btn btn-primary btn-sm",
                            onclick: {
                                let s = s.clone();
                                move |_| {
                                    let mut g = GroceryItem::new(
                                        s.name.clone(),
                                        s.aisle.clone(),
                                        s.amount_hint.clone(),
                                        format!("Unlocks {} recipe(s)", s.unlocked_recipes.len()),
                                    );
                                    g.unlocked_recipes = s.unlocked_recipes.clone();
                                    g.rescues_items = s.rescues_items.clone();
                                    g.auto_suggested = true;
                                    state.add_grocery(g);
                                }
                            },
                            "+ Add"
                        }
                    }
                }
            }
        }

        // Manual grocery entry
        div { class: "card",
            div { class: "section-title", "Add Custom Item" }
            div { class: "form-row",
                div { class: "field-col",
                    input {
                        class: "input",
                        r#type: "text",
                        placeholder: "Item name (e.g. Lemons)",
                        value: "{new_name}",
                        oninput: move |e| new_name.set(e.value()),
                    }
                }
                div { style: "width: 90px;",
                    input {
                        class: "input",
                        r#type: "text",
                        placeholder: "Qty",
                        value: "{new_qty}",
                        oninput: move |e| new_qty.set(e.value()),
                    }
                }
                button {
                    class: "btn btn-primary",
                    onclick: move |_| {
                        let n = new_name.read().trim().to_string();
                        if n.is_empty() {
                            return;
                        }
                        let g = GroceryItem::new(
                            n,
                            new_aisle.read().clone(),
                            new_qty.read().trim(),
                            "Added manually",
                        );
                        state.add_grocery(g);
                        new_name.set(String::new());
                    },
                    "Add"
                }
            }
            div { class: "pill-row",
                for aisle in ["Produce", "Dairy & Eggs", "Meat & Seafood", "Bakery", "Pasta, Grains & Dry", "Condiments & Oils"] {
                    button {
                        class: if *new_aisle.read() == aisle { "pill pill-active" } else { "pill" },
                        onclick: move |_| new_aisle.set(aisle.to_string()),
                        "{aisle}"
                    }
                }
            }
        }

        // Current Shopping List grouped by supermarket aisle
        div { class: "section-header",
            div { class: "section-title", "Shopping List ({groceries.len()})" }
            if checked_count > 0 {
                button {
                    class: "btn btn-primary btn-sm",
                    onclick: move |_| state.move_checked_groceries_to_fridge(),
                    "Move {checked_count} Checked to Fridge"
                }
            }
        }

        if grouped.is_empty() {
            div { class: "card empty-state",
                div { class: "section-title", "Your list is empty" }
                p { class: "muted", "Tap + Add on any smart suggestion above or enter items manually." }
            }
        } else {
            for (aisle, items) in grouped {
                div { class: "card", key: "{aisle}",
                    div { class: "field-label", "{aisle}" }
                    for (idx, g) in items.iter().enumerate() {
                        div {
                            key: "{g.id}",
                            class: if idx + 1 == items.len() { "grocery-row grocery-row-last" } else { "grocery-row" },
                            div { class: "item-actions",
                                button {
                                    class: if g.checked { "btn btn-primary btn-sm" } else { "btn btn-sm" },
                                    onclick: {
                                        let g = g.clone();
                                        move |_| state.toggle_grocery(g.clone())
                                    },
                                    if g.checked { "Done" } else { "Check" }
                                }
                                div {
                                    div {
                                        class: if g.checked { "item-name text-strike" } else { "item-name" },
                                        style: "font-size: 14px;",
                                        "{g.name} "
                                        span { class: "muted", "({g.quantity})" }
                                    }
                                    if !g.reason.is_empty() {
                                        div { class: "muted", "{g.reason}" }
                                    }
                                }
                            }
                            button {
                                class: "btn btn-danger btn-sm",
                                onclick: {
                                    let id = g.id.clone();
                                    move |_| state.delete_grocery(&id)
                                },
                                "Remove"
                            }
                        }
                    }
                }
            }
        }
    }
}
