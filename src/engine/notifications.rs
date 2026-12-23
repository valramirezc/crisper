use crate::domain::{AlertSeverity, ExpirationAlert, FridgeItem, NotificationSettings};
use crate::storage::Database;
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledNotification {
    pub id: String,
    pub item_id: String,
    pub title: String,
    pub body: String,
    pub fire_on: NaiveDate,
    pub fire_hour: u8,
    pub severity: AlertSeverity,
}

/// Evaluates all active fridge items against the user's notification lead window
/// and merges persisted acknowledge / snooze state.
pub fn evaluate_alerts(
    items: &[FridgeItem],
    settings: &NotificationSettings,
    db: &Database,
    today: NaiveDate,
) -> Vec<ExpirationAlert> {
    if !settings.enabled {
        return Vec::new();
    }

    let mut alerts = Vec::new();
    for item in items {
        let days_left = item.days_left(today);
        let severity = if days_left < 0 {
            if !settings.include_expired {
                continue;
            }
            AlertSeverity::Expired
        } else if days_left <= settings.critical_days {
            AlertSeverity::Critical
        } else if days_left <= (settings.critical_days + 2).min(settings.lead_days) {
            AlertSeverity::Soon
        } else if days_left <= settings.lead_days {
            AlertSeverity::Upcoming
        } else {
            continue;
        };

        let key = format!(
            "{}:{}:{}",
            item.id,
            item.expires_on.format("%Y-%m-%d"),
            severity.as_str()
        );
        let (acknowledged, snoozed_until) = db.get_alert_state(&key).unwrap_or((false, None));
        if let Some(until) = snoozed_until {
            if until > today {
                continue;
            }
        }

        let message = match severity {
            AlertSeverity::Expired => {
                let ago = -days_left;
                format!(
                    "{} ({}) expired {} day{} ago. Inspect and remove or compost.",
                    item.name,
                    item.zone.short_label(),
                    ago,
                    if ago == 1 { "" } else { "s" }
                )
            }
            AlertSeverity::Critical if days_left == 0 => {
                format!(
                    "{} in {} expires today — prioritize it for your next meal.",
                    item.name,
                    item.zone.short_label()
                )
            }
            AlertSeverity::Critical => {
                format!(
                    "{} in {} expires tomorrow ({}).",
                    item.name,
                    item.zone.short_label(),
                    item.expires_on.format("%b %d")
                )
            }
            AlertSeverity::Soon | AlertSeverity::Upcoming => {
                format!(
                    "{} in {} expires in {} days ({}).",
                    item.name,
                    item.zone.short_label(),
                    days_left,
                    item.expires_on.format("%b %d")
                )
            }
        };

        alerts.push(ExpirationAlert {
            key,
            item_id: item.id.clone(),
            item_name: item.name.clone(),
            zone_label: item.zone.label().to_string(),
            expires_on: item.expires_on,
            days_left,
            severity,
            message,
            acknowledged,
            snoozed_until,
        });
    }

    alerts.sort_by_key(|a| (a.acknowledged, a.severity, a.days_left, a.item_name.clone()));
    alerts
}

/// Builds upcoming local OS notification triggers to hand to Android AlarmManager
/// or iOS UNUserNotificationCenter via the platform bridge.
pub fn build_os_notifications(
    items: &[FridgeItem],
    settings: &NotificationSettings,
    today: NaiveDate,
) -> Vec<ScheduledNotification> {
    if !settings.enabled {
        return Vec::new();
    }
    let mut plan = Vec::new();
    for item in items {
        let lead_date = item.expires_on - Duration::days(settings.lead_days.max(1));
        if lead_date >= today {
            plan.push(ScheduledNotification {
                id: format!("crisper:{}:lead", item.id),
                item_id: item.id.clone(),
                title: format!("Use {} soon", item.name),
                body: format!(
                    "In {} · expires {} ({} days notice)",
                    item.zone.short_label(),
                    item.expires_on.format("%b %d"),
                    settings.lead_days
                ),
                fire_on: lead_date,
                fire_hour: settings.digest_hour,
                severity: AlertSeverity::Upcoming,
            });
        }
        let crit_date = item.expires_on - Duration::days(settings.critical_days.max(0));
        if crit_date >= today {
            plan.push(ScheduledNotification {
                id: format!("crisper:{}:crit", item.id),
                item_id: item.id.clone(),
                title: format!("Last call: {}", item.name),
                body: format!(
                    "In {} · expires {}",
                    item.zone.short_label(),
                    item.expires_on.format("%b %d")
                ),
                fire_on: crit_date,
                fire_hour: settings.digest_hour,
                severity: AlertSeverity::Critical,
            });
        }
    }
    plan.sort_by_key(|n| (n.fire_on, n.fire_hour, n.title.clone()));
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{FridgeZone, ItemCategory, ItemSource};

    #[test]
    fn evaluates_and_snoozes_alerts() {
        let db = Database::open_in_memory().unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let items = vec![
            FridgeItem::new(
                "Milk",
                ItemCategory::Dairy,
                FridgeZone::Door,
                1.0,
                "L",
                today - Duration::days(5),
                today,
                ItemSource::Barcode,
            ),
            FridgeItem::new(
                "Pasta",
                ItemCategory::GrainsDry,
                FridgeZone::Pantry,
                500.0,
                "g",
                today,
                today + Duration::days(120),
                ItemSource::Manual,
            ),
        ];
        let settings = NotificationSettings::default();
        let alerts = evaluate_alerts(&items, &settings, &db, today);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].severity, AlertSeverity::Critical);

        db.snooze_alert(&alerts[0].key, today + Duration::days(1))
            .unwrap();
        let after_snooze = evaluate_alerts(&items, &settings, &db, today);
        assert!(after_snooze.is_empty());
    }
}
