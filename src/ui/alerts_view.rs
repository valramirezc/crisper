use crate::domain::{AlertSeverity, ItemStatus};
use crate::ui::app::{ActiveTab, use_app_state};
use crate::ui::prelude::*;
use chrono::Duration;

#[component]
pub fn AlertsView() -> Element {
    let mut state = use_app_state();
    let alerts = state.alerts.read().clone();
    let stats = state.waste_stats.read().clone();
    let notif = state.notif_settings.read().clone();
    let scheduled = *state.scheduled_count.read();
    let today = state.today;
    let mut tab_sig = state.tab;

    rsx! {
        div { class: "card",
            div { class: "section-header",
                div {
                    div { class: "section-title", "Expiration Notifications" }
                    div { class: "muted",
                        "Notifying {notif.lead_days}d ahead · Critical at {notif.critical_days}d · Digest {notif.digest_hour:02}:00"
                    }
                }
                span { class: "badge urgency-fresh", "{scheduled} OS reminders queued" }
            }
            div { class: "hero-grid",
                div { class: "stat-tile stat-tile-ok",
                    div { class: "stat-value stat-value-ok", "{stats.consumed_count}" }
                    div { class: "stat-label", "Items Saved" }
                }
                div { class: "stat-tile stat-tile-danger",
                    div { class: "stat-value stat-value-danger", "{stats.wasted_count}" }
                    div { class: "stat-label", "Items Wasted" }
                }
                div { class: "stat-tile",
                    div { class: "stat-value", "{stats.save_rate_pct()}%" }
                    div { class: "stat-label", "Save Rate" }
                }
            }
        }

        if alerts.is_empty() {
            div { class: "card empty-state",
                div { class: "section-title", "All clear!" }
                p { class: "muted", "Nothing is expiring within your {notif.lead_days}-day alert window." }
                button {
                    class: "btn btn-primary btn-sm",
                    onclick: move |_| tab_sig.set(ActiveTab::Fridge),
                    "Back to Fridge"
                }
            }
        } else {
            for alert in alerts {
                div {
                    key: "{alert.key}",
                    class: match alert.severity {
                        AlertSeverity::Expired | AlertSeverity::Critical => "card card-urgent",
                        AlertSeverity::Soon | AlertSeverity::Upcoming => "card card-soon",
                    },
                    div { class: "item-top",
                        div {
                            div { class: "item-name", "{alert.item_name}" }
                            div { class: "muted", "{alert.message}" }
                        }
                        span {
                            class: match alert.severity {
                                AlertSeverity::Expired => "badge urgency-expired",
                                AlertSeverity::Critical => "badge urgency-critical",
                                AlertSeverity::Soon => "badge urgency-soon",
                                AlertSeverity::Upcoming => "badge urgency-upcoming",
                            },
                            "{alert.severity.label()}"
                        }
                    }
                    div { class: "item-actions",
                        button {
                            class: "btn btn-primary btn-sm",
                            onclick: {
                                let id = alert.item_id.clone();
                                let name = alert.item_name.clone();
                                move |_| state.mark_item_status(&id, &name, ItemStatus::Consumed)
                            },
                            "Used It"
                        }
                        button {
                            class: "btn btn-sm",
                            onclick: move |_| tab_sig.set(ActiveTab::Recipes),
                            "Cook With It"
                        }
                        button {
                            class: "btn btn-sm",
                            onclick: {
                                let key = alert.key.clone();
                                move |_| {
                                    {
                                        let db_arc = state.db.read().clone();
                                        let db = db_arc.lock().unwrap();
                                        let _ = db.snooze_alert(&key, today + Duration::days(1));
                                    }
                                    state.reload();
                                    state.notify("Snoozed reminder until tomorrow");
                                }
                            },
                            "Snooze 1d"
                        }
                        if !alert.acknowledged {
                            button {
                                class: "btn btn-sm",
                                onclick: {
                                    let key = alert.key.clone();
                                    move |_| {
                                        {
                                            let db_arc = state.db.read().clone();
                                            let db = db_arc.lock().unwrap();
                                            let _ = db.acknowledge_alert(&key);
                                        }
                                        state.reload();
                                    }
                                },
                                "Dismiss"
                            }
                        }
                        button {
                            class: "btn btn-danger btn-sm",
                            onclick: {
                                let id = alert.item_id.clone();
                                let name = alert.item_name.clone();
                                move |_| state.mark_item_status(&id, &name, ItemStatus::Wasted)
                            },
                            "Discard"
                        }
                    }
                }
            }
        }
    }
}
