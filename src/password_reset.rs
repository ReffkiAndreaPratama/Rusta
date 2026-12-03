//! Password reset (Laravel `Password`). Tokens stored hashed in `password_resets`.

use crate::orm::{Database, Row};

pub const TABLE: &str = "password_resets";
const TOKEN_TTL_SECONDS: u64 = 60 * 60; // 1 hour

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn ensure_table(db: &Database) {
    db.create_table(TABLE);
}

/// Create a password reset token for `email`. Returns the plaintext token (email it to user).
pub fn create_token(db: &Database, email: &str) -> String {
    ensure_table(db);
    let token = crate::hashing::random_token(32);
    let hash = crate::hashing::sha256_hex(&token);
    // remove existing for email
    db.delete_where(TABLE, "email", &email.into());
    let mut row = Row::new();
    row.insert("email".into(), email.into());
    row.insert("token".into(), hash.into());
    row.insert("created_at".into(), now().into());
    db.insert(TABLE, row);
    token
}

/// Send a reset link email. `link` receives the token; returns whether sent.
pub fn send_reset_link(
    db: &Database,
    mailer: &dyn crate::mail::Mailer,
    email: &str,
    link_base: &str,
) -> Result<bool, String> {
    let token = create_token(db, email);
    let link = format!(
        "{link_base}?token={token}&email={}",
        crate::http::url_encode(email)
    );
    let mail = crate::mail::Mail::new()
        .to(email)
        .subject("Reset your password")
        .html(&format!("<p>Reset your password:</p><p><a href=\"{link}\">{link}</a></p><p>This link expires in 1 hour.</p>"));
    mailer.send(&mail)?;
    Ok(true)
}

/// Verify a token for an email.
pub fn verify_token(db: &Database, email: &str, token: &str) -> bool {
    ensure_table(db);
    let hash = crate::hashing::sha256_hex(token);
    let rows = db.table_rows(TABLE);
    for r in rows {
        let email_match = r.get("email").and_then(|v| v.as_str()) == Some(email);
        let token_match = r.get("token").and_then(|v| v.as_str()) == Some(hash.as_str());
        let created = r.get("created_at").and_then(|v| v.as_u64()).unwrap_or(0);
        let fresh = now().saturating_sub(created) <= TOKEN_TTL_SECONDS;
        if email_match && token_match && fresh {
            return true;
        }
    }
    false
}

/// Reset a password. `set_password` is called with (email, new_password) to persist; on success token is consumed.
pub fn reset<F: FnOnce(&str, &str) -> Result<(), String>>(
    db: &Database,
    email: &str,
    token: &str,
    new_password: &str,
    set_password: F,
) -> Result<(), String> {
    if !verify_token(db, email, token) {
        return Err("invalid or expired token".to_string());
    }
    set_password(email, new_password)?;
    db.delete_where(TABLE, "email", &email.into());
    Ok(())
}

/// Hash a new password for storage.
pub fn hash_new_password(password: &str) -> String {
    crate::hashing::hash_password(password)
}
