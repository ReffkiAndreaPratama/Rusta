//! Password hashing (PBKDF2-HMAC-SHA256), random tokens, SHA-256.

use base64::Engine;
use hmac::Hmac;
use sha2::{Digest, Sha256};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const PBKDF2_ITERATIONS: u32 = 100_000;
const PBKDF2_PREFIX: &str = "pbkdf2-sha256";

/// SHA-256 hex digest.
pub fn sha256_hex(data: impl AsRef<[u8]>) -> String {
    let mut h = Sha256::new();
    h.update(data.as_ref());
    hex(&h.finalize())
}

pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// HMAC-SHA256 hex.
pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    use hmac::Mac;
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("hmac key");
    mac.update(data);
    hex(&mac.finalize().into_bytes())
}

/// Random bytes.
pub fn random_bytes(n: usize) -> Vec<u8> {
    use rand::RngCore;
    let mut buf = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut buf);
    buf
}

/// Random URL-safe token of `len` chars.
pub fn random_token(len: usize) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char)
        .collect()
}

/// Random numeric string of `len` digits.
pub fn random_numeric(len: usize) -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| rng.gen_range(0..10).to_string())
        .collect::<String>()
}

/// Generate an application key (`base64:...` 32 bytes).
pub fn generate_app_key() -> String {
    format!("base64:{}", B64.encode(random_bytes(32)))
}

/// Hash a password. Format: `pbkdf2-sha256$iterations$salt_b64$hash_b64`.
pub fn hash_password(password: &str) -> String {
    let salt = random_bytes(16);
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut out);
    format!(
        "{PBKDF2_PREFIX}${PBKDF2_ITERATIONS}${}${}",
        B64.encode(&salt),
        B64.encode(out)
    )
}

/// Verify a password against a hash produced by `hash_password`.
pub fn verify_password(password: &str, hashed: &str) -> bool {
    let parts: Vec<&str> = hashed.split('$').collect();
    if parts.len() != 4 || parts[0] != PBKDF2_PREFIX {
        return false;
    }
    let iterations: u32 = match parts[1].parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let salt = match B64.decode(parts[2]) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let expected = match B64.decode(parts[3]) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let mut out = vec![0u8; expected.len()];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, iterations, &mut out);
    // constant-time compare
    constant_time_eq(&out, &expected)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Whether a password needs rehashing (e.g. old format).
pub fn needs_rehash(hashed: &str) -> bool {
    !hashed.starts_with(PBKDF2_PREFIX)
}
