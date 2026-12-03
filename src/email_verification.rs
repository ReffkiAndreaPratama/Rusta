//! Email verification (Laravel `MustVerifyEmail`, `email.verify`).

use crate::orm::{Database, Row};

pub const TABLE: &str = "email_verifications";
const TTL_SECONDS: u64 = 60 * 60 * 24;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// A model that requires email verification.
pub trait MustVerifyEmail {
    fn email(&self) -> String;
    fn email_verified_at(&self) -> Option<String>;
    fn has_verified_email(&self) -> bool {
        self.email_verified_at()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
    }
}

/// Issue a verification token for `email`; returns plaintext token.
pub fn create_verification(db: &Database, email: &str) -> String {
    db.create_table(TABLE);
    let token = crate::hashing::random_token(32);
    let hash = crate::hashing::sha256_hex(&token);
    db.delete_where(TABLE, "email", &email.into());
    let mut row = Row::new();
    row.insert("email".into(), email.into());
    row.insert("token".into(), hash.into());
    row.insert("created_at".into(), now().into());
    db.insert(TABLE, row);
    token
}

/// Send a verification email.
pub fn send_verification(
    db: &Database,
    mailer: &dyn crate::mail::Mailer,
    email: &str,
    verify_url_base: &str,
) -> Result<(), String> {
    let token = create_verification(db, email);
    let link = format!(
        "{verify_url_base}?email={}&token={token}",
        crate::http::url_encode(email)
    );
    let mail = crate::mail::Mail::new()
        .to(email)
        .subject("Verify your email")
        .html(&format!(
            "<p>Verify your email:</p><p><a href=\"{link}\">{link}</a></p>"
        ));
    mailer.send(&mail)
}

/// Verify `email` + `token`; on success marks verified (caller persists `email_verified_at`).
pub fn verify(db: &Database, email: &str, token: &str) -> bool {
    db.create_table(TABLE);
    let hash = crate::hashing::sha256_hex(token);
    let rows = db.table_rows(TABLE);
    for r in rows {
        let email_match = r.get("email").and_then(|v| v.as_str()) == Some(email);
        let token_match = r.get("token").and_then(|v| v.as_str()) == Some(hash.as_str());
        let created = r.get("created_at").and_then(|v| v.as_u64()).unwrap_or(0);
        if email_match && token_match && now().saturating_sub(created) <= TTL_SECONDS {
            db.delete_where(TABLE, "email", &email.into());
            return true;
        }
    }
    false
}
