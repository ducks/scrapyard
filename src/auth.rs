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
fn password(f: &Form) -> Result<&str> {
    let password = f.get("password").map_or("", String::as_str);
    require(
        password.chars().count() >= 12 && password.len() <= 256,
        "Use at least 12 characters and at most 256 bytes for your password.",
    )?;
    Ok(password)
}
pub fn password_hash(f: &Form) -> Result<String> {
    let salt = SaltString::encode_b64(uuid::Uuid::new_v4().as_bytes())
        .map_err(|_| anyhow::anyhow!("salt"))?;
    Ok(Argon2::default()
        .hash_password(password(f)?.as_bytes(), &salt)
        .map_err(|_| anyhow::anyhow!("hash"))?
        .to_string())
}
pub fn confirm(db: &Connection, username: &str, f: &Form) -> Result<String> {
    let pass = password(f)?;
    let stored: Option<String> = db
        .query_row(
            "SELECT password_hash FROM users WHERE username=?",
            [username],
            |r| r.get(0),
        )
        .optional()?;
    let Some(hash) = stored else {
        password_hash(f)?;
        return Err(Problem("Invalid username or password.").into());
    };
    require(
        PasswordHash::new(&hash).ok().is_some_and(|p| {
            Argon2::default()
                .verify_password(pass.as_bytes(), &p)
                .is_ok()
        }),
        "Invalid username or password.",
    )?;
    Ok(hash)
}
fn handle(f: &Form) -> Result<String> {
    let username = value(f, "username").to_ascii_lowercase();
    require(
        (3..=32).contains(&username.len())
            && username
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        "Use 3–32 letters, digits, underscores or hyphens.",
    )?;
    Ok(username)
}
pub fn bootstrap(db: &mut Connection, f: &Form) -> Result<()> {
    let name = handle(f)?;
    let hash = password_hash(f)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    require(tx.execute("INSERT INTO users(username,password_hash) SELECT ?,? WHERE NOT EXISTS(SELECT 1 FROM users)",params![name,hash])?==1,"Bootstrap requires an empty installation.")?;
    crate::admin::promote(&tx, &name)?;
    tx.commit()?;
    Ok(())
}
pub fn authenticate(db: &mut Connection, cfg: &Config, f: &Form, register: bool) -> Result<String> {
    let username = handle(f)?;
    let hash = if register {
        require(cfg.registration, "Registration is closed.")?;
        password_hash(f)?
    } else {
        confirm(db, &username, f)?
    };
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if register {
        if cfg.invite_only {
            require(
                tx.execute(
                    "DELETE FROM invitations WHERE digest=? AND expires>unixepoch()",
                    [digest(value(f, "invite"))],
                )? == 1,
                "Invalid or expired invitation.",
            )?;
        }
        require(
            tx.execute(
                "INSERT OR IGNORE INTO users(username,password_hash) VALUES(?,?)",
                params![username, hash],
            )? == 1,
            "Username is unavailable.",
        )?;
        if cfg.sendmail.is_some() {
            crate::account::verify(&tx, f, tx.last_insert_rowid(), "register")?;
        }
    }
    let token = id();
    tx.execute("DELETE FROM sessions WHERE expires<=unixepoch()", [])?;
    require(tx.execute("INSERT INTO sessions SELECT ?,id,?,unixepoch()+? FROM users WHERE username=? AND password_hash=? AND id NOT IN (SELECT owner FROM suspended)",params![digest(&token),id(),cfg.session_hours*3600,username,hash])?==1,"Account unavailable.")?;
    tx.commit()?;
    Ok(token)
}
