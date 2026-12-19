use crate::model::*;
use anyhow::Result;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
pub struct Session {
    pub owner: i64,
    pub username: String,
    pub csrf: String,
}
pub(crate) fn digest(secret: &str) -> Vec<u8> {
    Sha256::digest(secret.as_bytes()).to_vec()
}
pub fn lookup(db: &Connection, secret: &str) -> Result<Option<Session>> {
    Ok(db.query_row("SELECT owner,username,csrf FROM sessions JOIN users ON owner=users.id WHERE digest=? AND expires>unixepoch()",[digest(secret)],|r|Ok(Session{owner:r.get(0)?,username:r.get(1)?,csrf:r.get(2)?})).optional()?)
}
pub fn logout(db: &Connection, secret: &str) -> Result<()> {
    db.execute(
        "DELETE FROM sessions WHERE digest=? OR expires<=unixepoch()",
        [digest(secret)],
    )?;
    Ok(())
}
pub fn authenticate(db: &mut Connection, cfg: &Config, f: &Form, register: bool) -> Result<String> {
    let username = value(f, "username").to_ascii_lowercase();
    let password = f.get("password").map_or("", String::as_str);
    require(
        (3..=32).contains(&username.len())
            && username
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        "Use 3–32 letters, digits, underscores or hyphens.",
    )?;
    require(
        password.chars().count() >= 12 && password.len() <= 256,
        "Use at least 12 characters and at most 256 bytes for your password.",
    )?;
    let argon = Argon2::default();
    let hash = if register {
        require(cfg.registration, "Registration is closed.")?;
        let salt = SaltString::encode_b64(uuid::Uuid::new_v4().as_bytes())
            .map_err(|_| anyhow::anyhow!("salt"))?;
        Some(
            argon
                .hash_password(password.as_bytes(), &salt)
                .map_err(|_| anyhow::anyhow!("hash"))?
                .to_string(),
        )
    } else {
        let stored: Option<String> = db
            .query_row(
                "SELECT password_hash FROM users WHERE username=?",
                [&username],
                |r| r.get(0),
            )
            .optional()?;
        let valid = stored
            .as_deref()
            .and_then(|s| PasswordHash::new(s).ok())
            .is_some_and(|p| argon.verify_password(password.as_bytes(), &p).is_ok());
        require(valid, "Invalid username or password.")?;
        None
    };
    let tx = db.transaction()?;
    if let Some(hash) = hash {
        require(
            tx.execute(
                "INSERT OR IGNORE INTO users(username,password_hash) VALUES(?,?)",
                params![username, hash],
            )? == 1,
            "Username is unavailable.",
        )?
    }
    let token = id();
    tx.execute("DELETE FROM sessions WHERE expires<=unixepoch()", [])?;
    tx.execute(
        "INSERT INTO sessions SELECT ?,id,?,unixepoch()+? FROM users WHERE username=?",
        params![digest(&token), id(), cfg.session_hours * 3600, username],
    )?;
    tx.commit()?;
    Ok(token)
}
