use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AlertSeverity {
    Expired,
    Critical,
    Soon,
    Upcoming,
}

impl AlertSeverity {
    pub fn label(self) -> &'static str {
        match self {
            AlertSeverity::Expired => "Expired",
            AlertSeverity::Critical => "Expires Today / Tomorrow",
            AlertSeverity::Soon => "Expiring Soon",
            AlertSeverity::Upcoming => "Coming Up",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AlertSeverity::Expired => "expired",
            AlertSeverity::Critical => "critical",
            AlertSeverity::Soon => "soon",
            AlertSeverity::Upcoming => "upcoming",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExpirationAlert {
    pub key: String,
    pub item_id: String,
    pub item_name: String,
    pub zone_label: String,
    pub expires_on: NaiveDate,
    pub days_left: i64,
    pub severity: AlertSeverity,
    pub message: String,
    pub acknowledged: bool,
    pub snoozed_until: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotificationSettings {
    pub enabled: bool,
    pub lead_days: i64,
    pub critical_days: i64,
    pub digest_hour: u8,
    pub include_expired: bool,
    pub auto_shorten_on_open: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            lead_days: 4,
            critical_days: 1,
            digest_hour: 9,
            include_expired: true,
            auto_shorten_on_open: true,
        }
    }
}
