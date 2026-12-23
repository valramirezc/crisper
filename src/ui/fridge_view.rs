use crate::domain::{FridgeItem, FridgeZone, ItemCategory, ItemStatus, UrgencyTier};
use crate::ui::app::{ActiveTab, use_app_state};
use crate::ui::prelude::*;
use chrono::Duration;

#[component]
pub fn FridgeView() -> Element {
    let mut state = use_app_state();
    let mut search = use_signal(String::new);
    let mut zone_filter = use_signal(|| Option::<FridgeZone>::None);
    let mut cat_filter = use_signal(|| Option::<ItemCategory>::None);
    let mut urgent_only = use_signal(|| false);
    let mut editing_id = use_signal(|| Option::<String>::None);

    let today = state.today;
    let all_items = state.items.read().clone();
    let stats = state.waste_stats.read().clone();
    let notif = state.notif_settings.read().clone();
    let alerts_count = state
        .alerts
        .read()
        .iter()
        .filter(|a| !a.acknowledged)
        .count();

    let query = search.read().trim().to_ascii_lowercase();
    let zf = *zone_filter.read();
    let cf = *cat_filter.read();
    let uo = *urgent_only.read();

    let filtered: Vec<FridgeItem> = all_items
        .iter()
        .filter(|item| {
            if let Some(z) = zf {
                if item.zone != z {
                    return false;
                }
            }
            if let Some(c) = cf {
                if item.category != c {
                    return false;
                }
            }
            if uo && item.days_left(today) > notif.lead_days {
                return false;
            }
            if !query.is_empty() {
                let hay = format!(
                    "{} {} {} {}",
                    item.name,
                    item.brand.clone().unwrap_or_default(),
                    item.zone.label(),
                    item.category.label()
                )
                .to_ascii_lowercase();
                if !hay.contains(&query) {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect();

    let mut tab_sig = state.tab;

    rsx! {
        // Urgent alert banner if anything needs attention
        if alerts_count > 0 {
            div { class: "alert-banner",
                span { "{alerts_count} expiration alert(s) need attention — eat urgent items first." }
                button {
                    class: "btn btn-danger btn-sm",
                    onclick: move |_| tab_sig.set(ActiveTab::Alerts),
                    "Review"
                }
            }
        }

        // Summary KPI strip
        div { class: "hero-grid",
            div { class: "stat-tile stat-tile-danger",
                div { class: "stat-value stat-value-danger", "{stats.expired_count}" }
                div { class: "stat-label", "Expired" }
            }
            div { class: "stat-tile stat-tile-warn",
                div { class: "stat-value stat-value-warn", "{stats.expiring_soon_count}" }
                div { class: "stat-label", "Expiring Soon" }
            }
            div { class: "stat-tile stat-tile-ok",
                div { class: "stat-value stat-value-ok", "{stats.active_count}" }
                div { class: "stat-label", "In Fridge" }
            }
            div { class: "stat-tile",
                div { class: "stat-value", "{stats.save_rate_pct()}%" }
                div { class: "stat-label", "Saved" }
            }
        }

        // Search & quick urgency filter
        div { class: "card",
            div { class: "form-row",
                div { class: "field-col",
                    input {
                        class: "input",
                        r#type: "text",
                        placeholder: "Search fridge by name, brand, shelf, or category...",
                        value: "{search}",
                        oninput: move |e| search.set(e.value()),
                    }
                }
                button {
                    class: if uo { "btn btn-warn" } else { "btn" },
                    onclick: move |_| urgent_only.set(!uo),
                    if uo { "Urgent Only" } else { "All Dates" }
                }
            }

            // Zone filter chips
            div { class: "pill-row",
                button {
                    class: if zf.is_none() { "pill pill-active" } else { "pill" },
                    onclick: move |_| zone_filter.set(None),
                    "All Zones"
                }
                for z in FridgeZone::ALL {
                    button {
                        key: "{z.as_str()}",
                        class: if zf == Some(*z) { "pill pill-active" } else { "pill" },
                        onclick: {
                            let z = *z;
                            move |_| zone_filter.set(Some(z))
                        },
                        "{z.short_label()}"
                    }
                }
            }

            // Category filter chips
            div { class: "pill-row",
                button {
                    class: if cf.is_none() { "pill pill-active" } else { "pill" },
                    onclick: move |_| cat_filter.set(None),
                    "All Types"
                }
                for c in [
                    ItemCategory::Produce,
                    ItemCategory::Dairy,
                    ItemCategory::Eggs,
                    ItemCategory::MeatFish,
                    ItemCategory::Prepared,
                    ItemCategory::Bakery,
                    ItemCategory::Condiments,
                ] {
                    button {
                        key: "{c.as_str()}",
                        class: if cf == Some(c) { "pill pill-active" } else { "pill" },
                        onclick: move |_| cat_filter.set(Some(c)),
                        "{c.label()}"
                    }
                }
            }
        }

        // Urgency-sorted list header
        div { class: "section-header",
            div { class: "section-title", "Consume First ({filtered.len()})" }
            button {
                class: "btn btn-primary btn-sm",
                onclick: move |_| tab_sig.set(ActiveTab::Add),
                "+ Add Item"
            }
        }

        if filtered.is_empty() {
            div { class: "card empty-state",
                div { class: "section-title", "No matching items" }
                p { class: "muted", "Clear filters or add something fresh from the supermarket." }
            }
        } else {
            for item in filtered {
                FridgeItemCard {
                    key: "{item.id}",
                    item: item.clone(),
                    is_editing: editing_id.read().as_deref() == Some(item.id.as_str()),
                    on_toggle_edit: {
                        let id = item.id.clone();
                        move |_| {
                            if editing_id.read().as_deref() == Some(id.as_str()) {
                                editing_id.set(None);
                            } else {
                                editing_id.set(Some(id.clone()));
                            }
                        }
                    },
                    on_update: move |updated| {
                        state.update_item(updated);
                    },
                    on_mark_status: move |(id, name, status): (String, String, ItemStatus)| {
                        state.mark_item_status(&id, &name, status);
                    },
                }
            }
        }
    }
}

#[component]
fn FridgeItemCard(
    item: FridgeItem,
    is_editing: bool,
    on_toggle_edit: EventHandler<()>,
    on_update: EventHandler<FridgeItem>,
    on_mark_status: EventHandler<(String, String, ItemStatus)>,
) -> Element {
    let state = use_app_state();
    let today = state.today;
    let notif = state.notif_settings.read().clone();
    let urgency = item.urgency(today);
    let ratio_pct = (item.shelf_life_ratio(today) * 100.0).round() as u32;
    let rel = item.relative_expiry_label(today);
    let exp_str = item.expires_on.format("%Y-%m-%d").to_string();

    let card_cls = match urgency {
        UrgencyTier::Expired | UrgencyTier::Critical => "card card-urgent",
        UrgencyTier::Soon | UrgencyTier::Upcoming => "card card-soon",
        UrgencyTier::Fresh => "card card-fresh",
    };
    let bar_cls = match urgency {
        UrgencyTier::Expired | UrgencyTier::Critical => "bar-fill-danger",
        UrgencyTier::Soon => "bar-fill-warn",
        UrgencyTier::Upcoming => "bar-fill-info",
        UrgencyTier::Fresh => "bar-fill-ok",
    };
    let badge_cls = format!("badge {}", urgency.css_class());

    let mut qty_draft = use_signal(|| format!("{}", item.quantity));
    let mut exp_draft = use_signal(|| exp_str.clone());

    rsx! {
        div { class: "{card_cls}",
            div { class: "item-top",
                div {
                    div { class: "item-name", "{item.name}" }
                    div { class: "item-meta",
                        span { class: "badge badge-neutral", "{item.zone.short_label()}" }
                        span { class: "badge badge-neutral", "{item.quantity_label()}" }
                        span { "{item.category.label()}" }
                        if let Some(brand) = &item.brand {
                            span { "· {brand}" }
                        }
                        if item.opened_on.is_some() {
                            span { class: "badge urgency-upcoming", "Opened" }
                        }
                    }
                }
                div {
                    span { class: "{badge_cls}", "{rel}" }
                }
            }

            div { class: "item-meta",
                span { "Expires: {exp_str}" }
                span { "· Added via {item.source.label()}" }
                if item.is_demo {
                    span { "· Sample" }
                }
            }

            div { class: "bar-track",
                div { class: "{bar_cls}", style: "width: {ratio_pct}%;" }
            }

            div { class: "item-actions",
                button {
                    class: "btn btn-primary btn-sm",
                    onclick: {
                        let id = item.id.clone();
                        let name = item.name.clone();
                        move |_| on_mark_status.call((id.clone(), name.clone(), ItemStatus::Consumed))
                    },
                    "Used It"
                }
                button {
                    class: "btn btn-sm",
                    onclick: {
                        let mut updated = item.clone();
                        move |_| {
                            let step = if updated.unit == "g" || updated.unit == "ml" {
                                100.0
                            } else if updated.quantity <= 1.0 {
                                0.5
                            } else {
                                1.0
                            };
                            if updated.quantity - step <= 0.05 {
                                on_mark_status.call((
                                    updated.id.clone(),
                                    updated.name.clone(),
                                    ItemStatus::Consumed,
                                ));
                            } else {
                                updated.quantity = (updated.quantity - step).max(0.1);
                                on_update.call(updated.clone());
                            }
                        }
                    },
                    "− Use Some"
                }
                if item.opened_on.is_none() {
                    button {
                        class: "btn btn-warn btn-sm",
                        onclick: {
                            let mut updated = item.clone();
                            move |_| {
                                updated.opened_on = Some(today);
                                if notif.auto_shorten_on_open {
                                    let max_exp = today + Duration::days(updated.category.opened_max_days());
                                    if updated.expires_on > max_exp {
                                        updated.expires_on = max_exp;
                                    }
                                }
                                on_update.call(updated.clone());
                            }
                        },
                        "Mark Opened"
                    }
                }
                button {
                    class: "btn btn-sm",
                    onclick: move |_| on_toggle_edit.call(()),
                    if is_editing { "Close Edit" } else { "Edit" }
                }
                button {
                    class: "btn btn-danger btn-sm",
                    onclick: {
                        let id = item.id.clone();
                        let name = item.name.clone();
                        move |_| on_mark_status.call((id.clone(), name.clone(), ItemStatus::Wasted))
                    },
                    "Wasted"
                }
            }

            if is_editing {
                div { class: "divider" }
                div { class: "form-row",
                    div { class: "field-col",
                        label { class: "field-label", "Quantity ({item.unit})" }
                        input {
                            class: "input input-sm",
                            r#type: "text",
                            value: "{qty_draft}",
                            oninput: move |e| qty_draft.set(e.value()),
                        }
                    }
                    div { class: "field-col",
                        label { class: "field-label", "Expires (YYYY-MM-DD)" }
                        if crate::platform::is_android() {
                            button {
                                class: "input input-sm",
                                style: "text-align: left; font-weight: 600;",
                                onclick: move |_| {
                                    let current = exp_draft.read().clone();
                                    if crate::platform::open_numeric_date_picker(&current) {
                                        spawn(async move {
                                            if let Some(picked) = crate::platform::wait_for_picked_date().await {
                                                exp_draft.set(picked);
                                            }
                                        });
                                    }
                                },
                                "{exp_draft}"
                            }
                        } else {
                            input {
                                class: "input input-sm",
                                r#type: "tel",
                                inputmode: "numeric",
                                value: "{exp_draft}",
                                oninput: move |e| exp_draft.set(e.value()),
                            }
                        }
                    }
                    button {
                        class: "btn btn-primary btn-sm",
                        onclick: {
                            let mut updated = item.clone();
                            move |_| {
                                if let Ok(q) = qty_draft.read().trim().parse::<f32>() {
                                    if q > 0.0 {
                                        updated.quantity = q;
                                    }
                                }
                                if let Ok(d) = chrono::NaiveDate::parse_from_str(exp_draft.read().trim(), "%Y-%m-%d") {
                                    updated.expires_on = d;
                                }
                                on_update.call(updated.clone());
                                on_toggle_edit.call(());
                            }
                        },
                        "Save"
                    }
                }
                div { class: "pill-row",
                    for (label, delta) in [("+1d", 1i64), ("+3d", 3), ("+7d", 7)] {
                        button {
                            class: "pill",
                            onclick: {
                                let mut updated = item.clone();
                                move |_| {
                                    updated.expires_on += Duration::days(delta);
                                    exp_draft.set(updated.expires_on.format("%Y-%m-%d").to_string());
                                    on_update.call(updated.clone());
                                }
                            },
                            "{label}"
                        }
                    }
                }
                div { class: "pill-row",
                    for z in FridgeZone::ALL {
                        button {
                            class: if item.zone == *z { "pill pill-active" } else { "pill" },
                            onclick: {
                                let mut updated = item.clone();
                                let z = *z;
                                move |_| {
                                    updated.zone = z;
                                    on_update.call(updated.clone());
                                }
                            },
                            "{z.short_label()}"
                        }
                    }
                }
            }
        }
    }
}
