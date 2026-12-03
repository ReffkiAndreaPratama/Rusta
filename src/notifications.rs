//! Notifications (Laravel `Notification`). mail + database channels.

use crate::mail::Mailer;
use crate::orm::{Database, Row};

/// A notifiable entity.
pub trait Notifiable {
    fn notifiable_id(&self) -> String;
    fn route_email(&self) -> Option<String>;
}

/// A notification.
pub trait Notification: Send + Sync {
    /// Channels: "mail", "database".
    fn channels(&self) -> Vec<String> {
        vec!["mail".into()]
    }
    /// Build mail for the `mail` channel.
    fn to_mail(&self, _notifiable: &dyn Notifiable) -> crate::mail::Mail;
    /// Build DB row for the `database` channel.
    fn to_database(&self, _notifiable: &dyn Notifiable) -> serde_json::Value {
        serde_json::Value::Null
    }
    fn name(&self) -> &str {
        std::any::type_name::<Self>()
    }
}

pub const NOTIFICATIONS_TABLE: &str = "notifications";

/// Send a notification to a notifiable.
pub fn send(
    db: &Database,
    mailer: &dyn Mailer,
    notifiable: &dyn Notifiable,
    notification: &dyn Notification,
) -> Result<(), String> {
    let channels = notification.channels();
    for ch in channels {
        match ch.as_str() {
            "mail" => {
                if let Some(email) = notifiable.route_email() {
                    let mail = notification.to_mail(notifiable).to(&email);
                    mailer.send(&mail)?;
                }
            }
            "database" => {
                db.create_table(NOTIFICATIONS_TABLE);
                let mut row = Row::new();
                row.insert("id".into(), crate::hashing::random_token(16).into());
                row.insert("type".into(), notification.name().into());
                row.insert("notifiable_id".into(), notifiable.notifiable_id().into());
                row.insert(
                    "data".into(),
                    notification.to_database(notifiable).to_string().into(),
                );
                row.insert("read_at".into(), serde_json::Value::Null);
                let ts = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
                row.insert("created_at".into(), ts.clone().into());
                row.insert("updated_at".into(), ts.into());
                db.insert(NOTIFICATIONS_TABLE, row);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Unread database notifications for a notifiable.
pub fn unread(db: &Database, notifiable_id: &str) -> Vec<Row> {
    db.create_table(NOTIFICATIONS_TABLE);
    db.table_rows(NOTIFICATIONS_TABLE)
        .into_iter()
        .filter(|r| r.get("notifiable_id").and_then(|v| v.as_str()) == Some(notifiable_id))
        .filter(|r| r.get("read_at").map(|v| v.is_null()).unwrap_or(true))
        .collect()
}

/// Mark a notification read.
pub fn mark_read(db: &Database, id: &str) {
    let ts = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut changes = Row::new();
    changes.insert("read_at".into(), ts.into());
    db.update_where(NOTIFICATIONS_TABLE, "id", &id.into(), changes);
}

/// Count unread.
pub fn unread_count(db: &Database, notifiable_id: &str) -> usize {
    unread(db, notifiable_id).len()
}
