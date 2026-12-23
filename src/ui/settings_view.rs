use crate::domain::DecisionModelWeights;
use crate::ui::app::use_app_state;
use crate::ui::prelude::*;

#[component]
pub fn SettingsView() -> Element {
    let mut state = use_app_state();
    let notif = state.notif_settings.read().clone();
    let weights = state.model_weights.read().clone();
    let mut export_preview = use_signal(|| Option::<String>::None);
    let initial_keys = use_hook(|| {
        let db_arc = state.db.read().clone();
        let db = db_arc.lock().unwrap();
        db.load_barcode_api_keys().unwrap_or_default()
    });
    let mut ean_token = use_signal(|| initial_keys.ean_search_token);
    let mut bl_key = use_signal(|| initial_keys.barcode_lookup_key);

    rsx! {
        div { class: "card",
            div { class: "section-title", "Expiration Notifications" }
            div { class: "item-actions",
                button {
                    class: if notif.enabled { "btn btn-primary btn-sm" } else { "btn btn-sm" },
                    onclick: {
                        let mut s = notif.clone();
                        move |_| {
                            s.enabled = !s.enabled;
                            state.save_notification_settings(s.clone());
                        }
                    },
                    if notif.enabled { "Alerts Enabled" } else { "Alerts Paused" }
                }
                button {
                    class: if notif.auto_shorten_on_open { "btn btn-primary btn-sm" } else { "btn btn-sm" },
                    onclick: {
                        let mut s = notif.clone();
                        move |_| {
                            s.auto_shorten_on_open = !s.auto_shorten_on_open;
                            state.save_notification_settings(s.clone());
                        }
                    },
                    if notif.auto_shorten_on_open { "Auto-Shorten Opened: On" } else { "Auto-Shorten Opened: Off" }
                }
            }

            div { class: "field-col",
                label { class: "field-label", "Warn Me Ahead Of Expiry" }
                div { class: "pill-row",
                    for d in [2i64, 3, 4, 5, 7] {
                        button {
                            class: if notif.lead_days == d { "pill pill-active" } else { "pill" },
                            onclick: {
                                let mut s = notif.clone();
                                move |_| {
                                    s.lead_days = d;
                                    state.save_notification_settings(s.clone());
                                }
                            },
                            "{d} days before"
                        }
                    }
                }
            }

            div { class: "field-col",
                label { class: "field-label", "Daily Digest Hour" }
                div { class: "pill-row",
                    for h in [7u8, 9, 12, 17, 19] {
                        button {
                            class: if notif.digest_hour == h { "pill pill-active" } else { "pill" },
                            onclick: {
                                let mut s = notif.clone();
                                move |_| {
                                    s.digest_hour = h;
                                    state.save_notification_settings(s.clone());
                                }
                            },
                            "{h:02}:00"
                        }
                    }
                }
            }
        }

        div { class: "card",
            div { class: "section-title", "Decision Model State" }
            div { class: "muted",
                "Zero cloud LLM needed — runs locally in <1ms using an online-adapted multi-criteria utility model."
            }
            div { class: "item-meta",
                span { class: "badge badge-neutral", "Feedback events: {weights.feedback_events}" }
                span { class: "badge badge-neutral", "Exploration: {(weights.exploration * 100.0).round() as u32}%" }
                span { class: "badge badge-neutral", "Urgency weight: {(weights.urgency_rescue * 100.0).round() as u32}%" }
            }
            button {
                class: "btn btn-sm",
                onclick: move |_| {
                    state.save_model_weights(DecisionModelWeights::default());
                    state.notify("Decision model weights reset to defaults");
                },
                "Reset Learned Weights"
            }
        }

        div { class: "card",
            div { class: "section-title", "Data & Sample Fridge" }
            div { class: "item-actions",
                button {
                    class: "btn btn-sm",
                    onclick: move |_| {
                        let json = {
                            let db_arc = state.db.read().clone();
                            let db = db_arc.lock().unwrap();
                            db.export_snapshot_json().unwrap_or_default()
                        };
                        export_preview.set(Some(json));
                    },
                    "Export JSON Snapshot"
                }
                button {
                    class: "btn btn-warn btn-sm",
                    onclick: move |_| {
                        let removed = {
                            let db_arc = state.db.read().clone();
                            let db = db_arc.lock().unwrap();
                            db.clear_demo_items().unwrap_or(0)
                        };
                        state.reload();
                        state.notify(format!("Cleared {removed} sample fridge items"));
                    },
                    "Clear Sample Items"
                }
                button {
                    class: "btn btn-sm",
                    onclick: move |_| {
                        {
                            let db_arc = state.db.read().clone();
                            let db = db_arc.lock().unwrap();
                            let _ = db.reset_demo_items(state.today);
                        }
                        state.reload();
                        state.notify("Restored sample fridge inventory");
                    },
                    "Restore Sample Items"
                }
            }
            if let Some(json) = export_preview.read().clone() {
                textarea {
                    class: "input",
                    rows: "8",
                    readonly: true,
                    value: "{json}",
                }
            }
        }
        div { class: "card",
            div { class: "section-title", "Barcode Lookup API Keys" }
            div { class: "muted",
                "Optional keys stored locally in SQLite. Lookup order: Local Cache → Open Food Facts (EN/FR/NL) → UPCitemdb → EAN-Search → Barcode Lookup."
            }
            div { class: "item-meta",
                span { class: "badge badge-neutral", "Open Food Facts: On" }
                span { class: "badge badge-neutral", "UPCitemdb: On" }
                span {
                    class: if !ean_token.read().trim().is_empty() { "badge urgency-fresh" } else { "badge badge-neutral" },
                    if !ean_token.read().trim().is_empty() { "EAN-Search: On" } else { "EAN-Search: Off" }
                }
                span {
                    class: if !bl_key.read().trim().is_empty() { "badge urgency-fresh" } else { "badge badge-neutral" },
                    if !bl_key.read().trim().is_empty() { "Barcode Lookup: On" } else { "Barcode Lookup: Off" }
                }
            }
            div { class: "field-col",
                label { class: "field-label", "EAN-Search.org Token" }
                input {
                    class: "input",
                    r#type: "text",
                    placeholder: "Paste token from ean-search.org",
                    value: "{ean_token}",
                    oninput: move |e| ean_token.set(e.value()),
                }
            }
            div { class: "field-col",
                label { class: "field-label", "Barcode Lookup v3 API Key" }
                input {
                    class: "input",
                    r#type: "text",
                    placeholder: "Paste key from barcodelookup.com",
                    value: "{bl_key}",
                    oninput: move |e| bl_key.set(e.value()),
                }
            }
            div { class: "item-actions",
                button {
                    class: "btn btn-primary btn-sm",
                    onclick: move |_| {
                        let keys = crate::storage::db::BarcodeApiKeys {
                            ean_search_token: ean_token.read().trim().to_string(),
                            barcode_lookup_key: bl_key.read().trim().to_string(),
                        };
                        {
                            let db_arc = state.db.read().clone();
                            let db = db_arc.lock().unwrap();
                            let _ = db.save_barcode_api_keys(&keys);
                        }
                        state.notify("Barcode API keys saved");
                    },
                    "Save Keys"
                }
                button {
                    class: "btn btn-sm",
                    onclick: move |_| {
                        ean_token.set(String::new());
                        bl_key.set(String::new());
                        let keys = crate::storage::db::BarcodeApiKeys::default();
                        {
                            let db_arc = state.db.read().clone();
                            let db = db_arc.lock().unwrap();
                            let _ = db.save_barcode_api_keys(&keys);
                        }
                        state.notify("Cleared barcode API keys");
                    },
                    "Clear Keys"
                }
            }
        }


        div { class: "card",
            div { class: "section-title", "Runtime Architecture" }
            div { class: "muted",
                "Renderer: Dioxus Native 0.8 (Blitz + Stylo + Taffy + Parley + Vello GPU via wgpu)"
            }
            div { class: "muted",
                "JavaScript Engine: None · WebView: None · Storage: Bundled SQLite (WAL mode)"
            }
        }
    }
}
