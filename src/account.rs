use crate::{
    auth::{Session, digest},
    model::*,
    store,
};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[derive(Default)]
pub struct Settings {
    pub email: String,
    pub sessions: usize,
}
pub fn settings(db: &Connection, user: i64) -> Result<Settings> {
    Ok(Settings {
        email: db
            .query_row("SELECT email FROM emails WHERE owner=?", [user], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or_default(),
        sessions: db.query_row(
            "SELECT count(*) FROM sessions WHERE owner=? AND expires>unixepoch()",
            [user],
            |r| r.get(0),
        )?,
    })
}
fn address(f: &Form) -> Result<String> {
    let email = value(f, "email").to_ascii_lowercase();
    let (local, domain) = email.split_once('@').unwrap_or_default();
    require(
        email.len() <= 254
            && !local.is_empty()
            && local.len() <= 64
            && !local.starts_with('-')
            && local
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
            && domain.contains('.')
            && domain.split('.').all(|label| {
                !label.is_empty()
                    && label
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            }),
        "Enter a valid email address.",
    )?;
    Ok(email)
}
pub fn send(
    db: &Connection,
    cfg: &Config,
    f: &Form,
    purpose: &str,
    user: Option<i64>,
) -> Result<()> {
    let program = cfg.sendmail.as_ref().ok_or(Problem("Email is disabled."))?;
    let email = address(f)?;
    let owner: Option<i64> = db
        .query_row("SELECT owner FROM emails WHERE email=?", [&email], |r| {
            r.get(0)
        })
        .optional()?;
    let (owner, page) = match purpose {
        "register" if cfg.registration && owner.is_none() => (None, "register"),
        "reset" if owner.is_some() => (owner, "recover"),
        "attach" if user.is_some() && owner.is_none() => (user, "settings"),
        _ => return Ok(()),
    };
    let code = id();
    db.execute("DELETE FROM challenges WHERE expires<=unixepoch()", [])?;
    db.execute(
        "INSERT INTO challenges VALUES(?,?,?,?,unixepoch()+900)",
        params![digest(&code), purpose, email, owner],
    )?;
    let mut child = Command::new(program)
        .args(["-i", "-t"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Start mail transport")?;
    let mut input = child.stdin.take().context("mail stdin")?;
    let sent = write!(
        input,
        "To: {email}\nSubject: {} / {purpose} code\nContent-Type: text/plain; charset=UTF-8\n\nEnter this code at {}/{page} within 15 minutes.\n\n{code}\n\nIf you did not request this, ignore this email.\n",
        cfg.name, cfg.origin
    );
    drop(input);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            break child.wait()?;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    };
    if sent.is_err() || !status.success() {
        db.execute("DELETE FROM challenges WHERE digest=?", [digest(&code)])?;
        anyhow::bail!("Mail transport failed")
    }
    Ok(())
}
/// Only consume in the transaction that applies the corresponding account change.
fn consume(db: &Connection, f: &Form, purpose: &str) -> Result<(String, Option<i64>)> {
    let data:(String,Option<i64>)=db.query_row("DELETE FROM challenges WHERE digest=? AND purpose=? AND expires>unixepoch() RETURNING email,owner",params![digest(value(f,"code")),purpose],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or(Problem("Invalid or expired email code."))?;
    db.execute(
        "DELETE FROM challenges WHERE email=? AND purpose=?",
        params![data.0, purpose],
    )?;
    Ok(data)
}
pub fn verify(db: &Connection, f: &Form, user: i64, purpose: &str) -> Result<()> {
    let (email, bound) = consume(db, f, purpose)?;
    require(
        if purpose == "attach" {
            bound == Some(user)
        } else {
            bound.is_none()
        },
        "This code belongs to another account.",
    )?;
    require(
        db.execute(
            "INSERT OR IGNORE INTO emails VALUES(?,?)",
            params![user, email],
        )? == 1,
        "Email already associated with an account.",
    )
}
pub fn reset(db: &mut Connection, f: &Form) -> Result<()> {
    let hash = crate::auth::password_hash(f)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let (email, user) = consume(&tx, f, "reset")?;
    let user = user.context("Missing reset owner")?;
    require(tx.execute("UPDATE users SET password_hash=? WHERE id=? AND EXISTS(SELECT 1 FROM emails WHERE owner=? AND email=?)",params![hash,user,user,email])?==1,"Account unavailable.")?;
    invalidate(&tx, user)?;
    tx.commit()?;
    Ok(())
}
pub fn invalidate(db: &Connection, user: i64) -> Result<()> {
    for table in ["sessions", "mcp_tokens", "challenges"] {
        db.execute(&format!("DELETE FROM {table} WHERE owner=?"), [user])?;
    }
    Ok(())
}
pub fn erase(db: &Connection, s: &Session, f: &Form) -> Result<()> {
    require(
        !crate::admin::is_admin(db, s.owner)?,
        "Transfer administration before deleting your account.",
    )?;
    require(
        value(f, "confirm") == s.username,
        "Type your username to confirm deletion.",
    )?;
    invalidate(db, s.owner)?;
    for table in ["builds", "items", "acquisitions"] {
        db.execute(&format!("DELETE FROM {table} WHERE owner=?"), [s.owner])?;
    }
    db.execute("DELETE FROM users WHERE id=?", [s.owner])?;
    Ok(())
}
pub fn export(db: &Connection, cfg: &Config, s: &Session) -> Result<String> {
    let data = store::workspace(db, s.owner)?;
    Ok(serde_json::to_string_pretty(&serde_json::json!({
        "username":s.username,"email":settings(db,s.owner)?.email,"currency":cfg.currency,"workspace":data
    }))?)
}
