use crate::domain::{
    DecisionModelWeights, ExpirationAlert, FeedbackAction, FridgeItem, GroceryItem,
    GrocerySuggestion, ItemStatus, NotificationSettings, Recipe, RecipeRecommendation, WasteStats,
};
use crate::engine::{
    build_os_notifications, compose_rescue_recipe, evaluate_alerts, rank_recipes, suggest_groceries,
};
use crate::platform::{
    platform_label, resolve_database_path, safe_area_insets_dp, sync_os_notifications,
};
use crate::storage::Database;
use crate::ui::add_view::AddView;
use crate::ui::alerts_view::AlertsView;
use crate::ui::fridge_view::FridgeView;
use crate::ui::groceries_view::GroceriesView;
use crate::ui::icons::*;
use crate::ui::prelude::*;
use crate::ui::recipes_view::RecipesView;
use crate::ui::settings_view::SettingsView;
use crate::ui::theme::APP_CSS;
use chrono::{Local, NaiveDate};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Fridge,
    Alerts,
    Add,
    Recipes,
    Groceries,
    Settings,
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub db: Signal<Arc<Mutex<Database>>>,
    pub today: NaiveDate,
    pub tab: Signal<ActiveTab>,
    pub items: Signal<Vec<FridgeItem>>,
    pub recipes: Signal<Vec<Recipe>>,
    pub groceries: Signal<Vec<GroceryItem>>,
    pub alerts: Signal<Vec<ExpirationAlert>>,
    pub recommendations: Signal<Vec<RecipeRecommendation>>,
    pub grocery_suggestions: Signal<Vec<GrocerySuggestion>>,
    pub waste_stats: Signal<WasteStats>,
    pub notif_settings: Signal<NotificationSettings>,
    pub model_weights: Signal<DecisionModelWeights>,
    pub scheduled_count: Signal<usize>,
    pub toast: Signal<Option<String>>,
    pub revision: Signal<u64>,
}

impl AppState {
    pub fn initialize() -> Self {
        let today = Local::now().date_naive();
        let path = resolve_database_path();
        let db = Database::open(&path)
            .or_else(|_| Database::open_in_memory())
            .expect("SQLite must initialize");
        let _ = db.seed_if_empty(today);

        let notif_settings = db.load_notification_settings().unwrap_or_default();
        let model_weights = db.load_model_weights().unwrap_or_default();
        let items = db.list_active_items().unwrap_or_default();
        let recipes = db.list_recipes().unwrap_or_default();
        let groceries = db.list_groceries().unwrap_or_default();
        let alerts = evaluate_alerts(&items, &notif_settings, &db, today);
        let recommendations = compute_recommendations(&items, &recipes, &model_weights, today);
        let grocery_suggestions = suggest_groceries(&recommendations, &groceries, 10);
        let waste_stats = db
            .waste_stats(today, notif_settings.lead_days)
            .unwrap_or_default();
        let os_plan = build_os_notifications(&items, &notif_settings, today);
        let scheduled_count = sync_os_notifications(&os_plan).unwrap_or(os_plan.len());

        Self {
            db: use_signal(|| Arc::new(Mutex::new(db))),
            today,
            tab: use_signal(|| ActiveTab::Fridge),
            items: use_signal(|| items),
            recipes: use_signal(|| recipes),
            groceries: use_signal(|| groceries),
            alerts: use_signal(|| alerts),
            recommendations: use_signal(|| recommendations),
            grocery_suggestions: use_signal(|| grocery_suggestions),
            waste_stats: use_signal(|| waste_stats),
            notif_settings: use_signal(|| notif_settings),
            model_weights: use_signal(|| model_weights),
            scheduled_count: use_signal(|| scheduled_count),
            toast: use_signal(|| None),
            revision: use_signal(|| 0),
        }
    }

    pub fn notify(&mut self, msg: impl Into<String>) {
        self.toast.set(Some(msg.into()));
    }

    pub fn reload(&mut self) {
        let notif = self.notif_settings.read().clone();
        let weights = self.model_weights.read().clone();
        let today = self.today;

        let (items, recipes, groceries, alerts, waste_stats) = {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let items = db.list_active_items().unwrap_or_default();
            let recipes = db.list_recipes().unwrap_or_default();
            let groceries = db.list_groceries().unwrap_or_default();
            let alerts = evaluate_alerts(&items, &notif, &db, today);
            let waste_stats = db.waste_stats(today, notif.lead_days).unwrap_or_default();
            (items, recipes, groceries, alerts, waste_stats)
        };

        let recs = compute_recommendations(&items, &recipes, &weights, today);
        let sugg = suggest_groceries(&recs, &groceries, 10);
        let os_plan = build_os_notifications(&items, &notif, today);
        let sched = sync_os_notifications(&os_plan).unwrap_or(os_plan.len());

        self.items.set(items);
        self.recipes.set(recipes);
        self.groceries.set(groceries);
        self.alerts.set(alerts);
        self.recommendations.set(recs);
        self.grocery_suggestions.set(sugg);
        self.waste_stats.set(waste_stats);
        self.scheduled_count.set(sched);
        let r = *self.revision.read();
        self.revision.set(r + 1);
    }

    pub fn add_item(&mut self, item: FridgeItem) {
        let name = item.name.clone();
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.upsert_item(&item);
        }
        self.reload();
        self.notify(format!("Added {name} to fridge"));
    }

    pub fn update_item(&mut self, item: FridgeItem) {
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.upsert_item(&item);
        }
        self.reload();
    }

    pub fn mark_item_status(&mut self, id: &str, name: &str, status: ItemStatus) {
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.set_item_status(id, status.clone());
        }
        self.reload();
        let label = match status {
            ItemStatus::Consumed => format!("Marked {name} used — nice save!"),
            ItemStatus::Wasted => format!("Logged {name} as wasted"),
            ItemStatus::Active => format!("Restored {name}"),
        };
        self.notify(label);
    }

    pub fn apply_recipe_feedback(&mut self, recipe: &Recipe, action: FeedbackAction) {
        let mut weights = self.model_weights.read().clone();
        weights.apply_feedback(recipe, action);
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.record_feedback(&recipe.id, action, self.today);
            if action == FeedbackAction::SavedToKnown {
                let mut promoted = recipe.clone();
                promoted.origin = crate::domain::RecipeOrigin::Known;
                promoted.favorite = true;
                let _ = db.upsert_recipe(&promoted);
            }
            let _ = db.save_model_weights(&weights);
        }
        self.model_weights.set(weights);
        self.reload();
        let msg = match action {
            FeedbackAction::Cooked => format!("Cooked {} — model updated!", recipe.title),
            FeedbackAction::Liked => format!("Liked {} — prioritizing similar ideas", recipe.title),
            FeedbackAction::Skipped => format!("Skipped {} — tuning recommendations", recipe.title),
            FeedbackAction::SavedToKnown => format!("Saved {} to Your Recipes", recipe.title),
        };
        self.notify(msg);
    }

    pub fn save_recipe(&mut self, recipe: Recipe) {
        let title = recipe.title.clone();
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.upsert_recipe(&recipe);
        }
        self.reload();
        self.notify(format!("Saved recipe: {title}"));
    }

    pub fn delete_recipe(&mut self, id: &str) {
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.delete_recipe(id);
        }
        self.reload();
        self.notify("Recipe removed");
    }

    pub fn add_grocery(&mut self, g: GroceryItem) {
        let name = g.name.clone();
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.upsert_grocery(&g);
        }
        self.reload();
        self.notify(format!("Added {name} to groceries"));
    }

    pub fn toggle_grocery(&mut self, mut g: GroceryItem) {
        g.checked = !g.checked;
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.upsert_grocery(&g);
        }
        self.reload();
    }

    pub fn delete_grocery(&mut self, id: &str) {
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.delete_grocery(id);
        }
        self.reload();
    }

    pub fn move_checked_groceries_to_fridge(&mut self) {
        let checked: Vec<GroceryItem> = self
            .groceries
            .read()
            .iter()
            .filter(|g| g.checked)
            .cloned()
            .collect();
        if checked.is_empty() {
            self.notify("Check off bought items first");
            return;
        }
        let count = checked.len();
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            for g in checked {
                let cat = infer_category_from_aisle(&g.aisle);
                let zone = cat.default_zone();
                let exp = self.today + chrono::Duration::days(cat.default_shelf_life_days());
                let item = FridgeItem::new(
                    g.name,
                    cat,
                    zone,
                    1.0,
                    if g.quantity.trim().is_empty() {
                        "pcs".to_string()
                    } else {
                        g.quantity
                    },
                    self.today,
                    exp,
                    crate::domain::ItemSource::Grocery,
                );
                let _ = db.upsert_item(&item);
            }
            let _ = db.clear_checked_groceries();
        }
        self.reload();
        self.notify(format!("Moved {count} groceries straight into your fridge!"));
    }

    pub fn save_notification_settings(&mut self, s: NotificationSettings) {
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.save_notification_settings(&s);
        }
        self.notif_settings.set(s);
        self.reload();
        self.notify("Notification preferences updated");
    }

    pub fn save_model_weights(&mut self, w: DecisionModelWeights) {
        {
            let db_arc = self.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.save_model_weights(&w);
        }
        self.model_weights.set(w);
        self.reload();
    }
}

fn compute_recommendations(
    items: &[FridgeItem],
    recipes: &[Recipe],
    weights: &DecisionModelWeights,
    today: NaiveDate,
) -> Vec<RecipeRecommendation> {
    let mut pool = recipes.to_vec();
    if let Some(rescue) = compose_rescue_recipe(items, today) {
        let dup = pool.iter().any(|r| r.title == rescue.title);
        if !dup {
            pool.push(rescue);
        }
    }
    rank_recipes(items, &pool, weights, today)
}

fn infer_category_from_aisle(aisle: &str) -> crate::domain::ItemCategory {
    let a = aisle.to_ascii_lowercase();
    if a.contains("produce") {
        crate::domain::ItemCategory::Produce
    } else if a.contains("egg") && !a.contains("dairy") {
        crate::domain::ItemCategory::Eggs
    } else if a.contains("dairy") {
        crate::domain::ItemCategory::Dairy
    } else if a.contains("meat") || a.contains("seafood") {
        crate::domain::ItemCategory::MeatFish
    } else if a.contains("bakery") {
        crate::domain::ItemCategory::Bakery
    } else if a.contains("beverage") || a.contains("drink") {
        crate::domain::ItemCategory::Drinks
    } else if a.contains("condiment") || a.contains("oil") {
        crate::domain::ItemCategory::Condiments
    } else if a.contains("pasta") || a.contains("grain") || a.contains("dry") {
        crate::domain::ItemCategory::GrainsDry
    } else {
        crate::domain::ItemCategory::Other
    }
}

#[component]
pub fn App() -> Element {
    let state = AppState::initialize();
    let _ = provide_context(state.clone());

    // Handle Android hardware / gesture back button cleanly.
    let mut tab_for_back = state.tab;
    dioxus_native::use_back_button(move || {
        if *tab_for_back.read() != ActiveTab::Fridge {
            tab_for_back.set(ActiveTab::Fridge);
        }
    });

    let active_tab = *state.tab.read();
    let unacked_alerts = state
        .alerts
        .read()
        .iter()
        .filter(|a| !a.acknowledged)
        .count();
    let pending_groceries = state
        .groceries
        .read()
        .iter()
        .filter(|g| !g.checked)
        .count();
    let toast_msg = state.toast.read().clone();
    let mut toast_sig = state.toast;
    let mut tab_sig = state.tab;

    let (top_inset, bottom_inset) = use_hook(safe_area_insets_dp);
    let top_bar_style = format!("padding-top: {}px;", top_inset + 12);
    let bottom_nav_style = format!("padding-bottom: {}px;", bottom_inset + 8);

    rsx! {
        style { "{APP_CSS}" }
        div { class: "app-shell",
            header { class: "top-bar", style: "{top_bar_style}",
                div { class: "brand-group",
                    div { class: "brand-logo",
                        IconSnowflake { size: 18 }
                    }
                    div {
                        div { class: "brand-title", "Crisper" }
                        div { class: "brand-subtitle", "{platform_label()}" }
                    }
                }
                button {
                    class: "icon-btn",
                    onclick: move |_| {
                        if *tab_sig.read() == ActiveTab::Settings {
                            tab_sig.set(ActiveTab::Fridge);
                        } else {
                            tab_sig.set(ActiveTab::Settings);
                        }
                    },
                    IconSliders { size: 15 }
                    span { if active_tab == ActiveTab::Settings { "Done" } else { "Settings" } }
                }
            }

            main { class: "content-scroll",
                match active_tab {
                    ActiveTab::Fridge => rsx! { FridgeView {} },
                    ActiveTab::Alerts => rsx! { AlertsView {} },
                    ActiveTab::Add => rsx! { AddView {} },
                    ActiveTab::Recipes => rsx! { RecipesView {} },
                    ActiveTab::Groceries => rsx! { GroceriesView {} },
                    ActiveTab::Settings => rsx! { SettingsView {} },
                }
            }

            if let Some(msg) = toast_msg {
                div { class: "toast-bar",
                    span { "{msg}" }
                    button {
                        class: "btn btn-sm",
                        onclick: move |_| toast_sig.set(None),
                        "OK"
                    }
                }
            }

            nav { class: "bottom-nav", style: "{bottom_nav_style}",
                NavButton {
                    label: "Fridge",
                    active: active_tab == ActiveTab::Fridge,
                    badge: None,
                    onclick: move |_| tab_sig.set(ActiveTab::Fridge),
                    IconFridge { size: 19 }
                }
                NavButton {
                    label: "Alerts",
                    active: active_tab == ActiveTab::Alerts,
                    badge: if unacked_alerts > 0 { Some(unacked_alerts) } else { None },
                    onclick: move |_| tab_sig.set(ActiveTab::Alerts),
                    IconBell { size: 19 }
                }
                NavButton {
                    label: "Add",
                    active: active_tab == ActiveTab::Add,
                    badge: None,
                    onclick: move |_| tab_sig.set(ActiveTab::Add),
                    IconPlus { size: 20 }
                }
                NavButton {
                    label: "Recipes",
                    active: active_tab == ActiveTab::Recipes,
                    badge: None,
                    onclick: move |_| tab_sig.set(ActiveTab::Recipes),
                    IconChef { size: 19 }
                }
                NavButton {
                    label: "Shop",
                    active: active_tab == ActiveTab::Groceries,
                    badge: if pending_groceries > 0 { Some(pending_groceries) } else { None },
                    onclick: move |_| tab_sig.set(ActiveTab::Groceries),
                    IconCart { size: 19 }
                }
            }
        }
    }
}

#[component]
fn NavButton(
    label: &'static str,
    active: bool,
    badge: Option<usize>,
    onclick: EventHandler<Event<dioxus_html::MouseData>>,
    children: Element,
) -> Element {
    let cls = if active {
        "nav-item nav-item-active"
    } else {
        "nav-item"
    };
    rsx! {
        button {
            class: "{cls}",
            onclick: move |evt| onclick.call(evt),
            div { class: "nav-badge-row",
                {children}
                if let Some(count) = badge {
                    span { class: "nav-badge", "{count}" }
                }
            }
            span { "{label}" }
        }
    }
}

pub fn use_app_state() -> AppState {
    consume_context::<AppState>()
}

#[allow(dead_code)]
fn _keep_rc(_: Rc<()>) {}
