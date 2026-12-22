use crate::{account, auth, model::*};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

#[derive(serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Quotas {
    pub builds: usize,
    pub items: usize,
    pub acquisitions: usize,
}
impl Default for Quotas {
    fn default() -> Self {
        Self {
            builds: 100,
            items: 2000,
            acquisitions: 500,
        }
    }
}
impl Quotas {
    pub fn check(&self, db: &Connection, user: i64, action: &str) -> Result<()> {
        let (table, limit) = match action {
            "add_build" => ("builds", self.builds),
            "add_item" => ("items", self.items),
            "add_bundle" => ("acquisitions", self.acquisitions),
            _ => return Ok(()),
        };
        let count: usize = db.query_row(
            &format!("SELECT count(*) FROM {table} WHERE owner=?"),
            [user],
            |r| r.get(0),
        )?;
        require(
            count < limit,
            "Account quota reached. Manage existing records in the dashboard.",
        )
    }
}
#[derive(Default)]
pub struct Panel {
    pub users: Vec<(String, bool, bool, i64, i64)>,
    pub reports: Vec<(String, String, String, String, String)>,
    pub hidden: Vec<(String, String, String)>,
    pub invites: usize,
}
pub fn is_admin(db: &Connection, user: i64) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM admins WHERE owner=?)",
        [user],
        |r| r.get(0),
    )?)
}
pub fn promote(db: &Connection, username: &str) -> Result<()> {
    require(db.execute("INSERT OR IGNORE INTO admins SELECT id FROM users WHERE username=? AND id NOT IN (SELECT owner FROM suspended)",[username])?==1,"Expected an active non-admin account.")
}
pub fn invite(db: &Connection, user: i64) -> Result<String> {
    require(is_admin(db, user)?, "Administrator required.")?;
    let code = id();
    db.execute("DELETE FROM invitations WHERE expires<=unixepoch()", [])?;
    db.execute(
        "INSERT INTO invitations VALUES(?,?,unixepoch()+604800)",
        params![auth::digest(&code), user],
    )?;
    Ok(code)
}
pub fn panel(db: &Connection) -> Result<Panel> {
    Ok(Panel{
        users:db.prepare("SELECT username,a.owner IS NOT NULL,s.owner IS NOT NULL,
            (SELECT count(*) FROM items WHERE owner=u.id),(SELECT count(*) FROM builds WHERE owner=u.id)
            FROM users u LEFT JOIN admins a ON a.owner=u.id LEFT JOIN suspended s ON s.owner=u.id ORDER BY username")?
            .query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?.collect::<rusqlite::Result<_>>()?,
        reports:db.prepare("SELECT u.username,p.slug,b.name,r.reason,reporter.username FROM reports r JOIN users u ON u.id=r.owner JOIN users reporter ON reporter.id=r.reporter
            JOIN publications p ON p.owner=r.owner AND p.build=r.build JOIN builds b ON b.id=r.build AND b.owner=r.owner WHERE p.listed=1 ORDER BY r.created DESC")?
            .query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?.collect::<rusqlite::Result<_>>()?,
        hidden:db.prepare("SELECT username,slug,b.name FROM hidden h JOIN publications p USING(owner,build) JOIN users u ON u.id=h.owner JOIN builds b ON b.owner=h.owner AND b.id=h.build")?
            .query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?.collect::<rusqlite::Result<_>>()?,
        invites:db.query_row("SELECT count(*) FROM invitations WHERE expires>unixepoch()",[],|r|r.get(0))?,
    })
}
pub fn report(db: &Connection, user: i64, f: &Form) -> Result<()> {
    let reason = value(f, "reason");
    require(
        !reason.is_empty() && reason.len() <= 1000,
        "Enter a short reason.",
    )?;
    let sql = format!(
        "INSERT OR IGNORE INTO reports(reporter,reason,owner,build) SELECT ?,?,p.owner,p.build {} AND u.username=? AND p.slug=? AND p.owner<>?",
        crate::community::LISTED
    );
    require(
        db.execute(
            &sql,
            params![user, reason, value(f, "handle"), value(f, "slug"), user],
        )? == 1,
        "Already reported or unavailable.",
    )
}
pub fn manage(db: &Connection, actor: i64, f: &Form) -> Result<()> {
    require(is_admin(db, actor)?, "Administrator required.")?;
    let action = value(f, "action");
    if action == "admin_revoke_invites" {
        db.execute("DELETE FROM invitations", [])?;
        return Ok(());
    }
    let handle = value(f, "id");
    let target: i64 = db
        .query_row("SELECT id FROM users WHERE username=?", [handle], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or(Problem("Unknown user."))?;
    require(actor != target, "Choose another account.")?;
    match action {
        "admin_promote" => promote(db, handle)?,
        "admin_demote" => {
            db.execute("DELETE FROM admins WHERE owner=?", [target])?;
        }
        "admin_suspend" => {
            require(
                !is_admin(db, target)?,
                "Remove administrator privileges first.",
            )?;
            db.execute("INSERT OR IGNORE INTO suspended VALUES(?)", [target])?;
            account::invalidate(db, target)?;
            db.execute("UPDATE publications SET listed=0 WHERE owner=?", [target])?;
            db.execute("UPDATE builds SET share=NULL WHERE owner=?", [target])?;
        }
        "admin_restore" => {
            db.execute("DELETE FROM suspended WHERE owner=?", [target])?;
        }
        "admin_hide" | "admin_release" | "admin_dismiss" => {
            let key: String = db
                .query_row(
                    "SELECT build FROM publications WHERE owner=? AND slug=?",
                    params![target, value(f, "slug")],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or(Problem("Unknown publication."))?;
            if action == "admin_hide" {
                db.execute(
                    "INSERT OR IGNORE INTO hidden VALUES(?,?)",
                    params![target, key],
                )?;
                crate::community::visibility(db, target, &key, "unshare")?;
            } else if action == "admin_release" {
                db.execute(
                    "DELETE FROM hidden WHERE owner=? AND build=?",
                    params![target, key],
                )?;
            }
            db.execute(
                "DELETE FROM reports WHERE owner=? AND build=?",
                params![target, key],
            )?;
        }
        _ => return Err(Problem("Unknown administrator action.").into()),
    }
    Ok(())
}
