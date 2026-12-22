use crate::model::*;
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
pub fn open(cfg: &Config) -> Result<Connection> {
    let db = Connection::open(&cfg.database)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.execute_batch("PRAGMA foreign_keys=ON")?;
    Ok(db)
}
pub fn init(cfg: &Config) -> Result<()> {
    let mut db = open(cfg)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let scalar = |sql: &str| tx.query_row(sql, [], |r| r.get::<_, i64>(0));
    match (
        scalar("PRAGMA application_id")?,
        scalar("PRAGMA user_version")?,
    ) {
        (0, 0) if scalar("SELECT count(*) FROM sqlite_master")? == 0 => {
            tx.execute_batch(include_str!("../migrations/001_accounts.sql"))?;
            tx.execute("INSERT INTO settings VALUES(?)", [&cfg.currency])?;
        }
        (1396920882, 1) => ensure!(
            tx.query_row("SELECT currency FROM settings", [], |r| r
                .get::<_, String>(0))?
                == cfg.currency,
            "Currency mismatch"
        ),
        _ => anyhow::bail!("Expected a Scrapyard accounts database or an empty file"),
    }
    tx.execute_batch(include_str!("../migrations/002_mcp.sql"))?;
    tx.execute_batch(include_str!("../migrations/003_profiles.sql"))?;
    tx.execute_batch(include_str!("../migrations/004_accounts.sql"))?;
    tx.execute_batch(include_str!("../migrations/005_administration.sql"))?;
    tx.commit()?;
    Ok(())
}
pub fn workspace(db: &Connection, user: i64) -> Result<Workspace> {
    let builds=db.prepare("SELECT b.id,name,description,stage,ifnull(share,''),count(item),ifnull(p.slug,'') FROM builds b LEFT JOIN publications p ON p.owner=b.owner AND p.build=b.id AND p.listed=1 LEFT JOIN assignments a ON a.owner=b.owner AND a.build=b.id WHERE b.owner=? GROUP BY b.id ORDER BY b.rowid DESC")?.query_map([user],|r|Ok(Build{id:r.get(0)?,name:r.get(1)?,description:r.get(2)?,stage:r.get(3)?,share:r.get(4)?,count:r.get(5)?,slug:r.get(6)?}))?.collect::<rusqlite::Result<_>>()?;
    let items=db.prepare("SELECT i.id,model,category,i.note,i.cost,ifnull(a.build,''),ifnull(b.name,''),ifnull(i.acquisition,''),ifnull(p.name,'') FROM items i LEFT JOIN assignments a ON a.owner=i.owner AND a.item=i.id LEFT JOIN builds b ON b.owner=i.owner AND b.id=a.build LEFT JOIN acquisitions p ON p.owner=i.owner AND p.id=i.acquisition WHERE i.owner=? ORDER BY i.rowid DESC")?.query_map([user],|r|Ok(Item{id:r.get(0)?,model:r.get(1)?,category:r.get(2)?,note:r.get(3)?,cost:amount(r.get(4)?),build:r.get(5)?,machine:r.get(6)?,acquisition:r.get(7)?,bundle:r.get(8)?}))?.collect::<rusqlite::Result<_>>()?;
    let bundles=db.prepare("SELECT p.id,name,p.cost,p.note,count(i.id) FROM acquisitions p LEFT JOIN items i ON p.owner=i.owner AND i.acquisition=p.id WHERE p.owner=? GROUP BY p.id ORDER BY p.rowid DESC")?.query_map([user],|r|Ok(Purchase{id:r.get(0)?,name:r.get(1)?,cost:amount(r.get(2)?),note:r.get(3)?,count:r.get(4)?}))?.collect::<rusqlite::Result<_>>()?;
    Ok(Workspace {
        builds,
        items,
        bundles,
    })
}
#[derive(Default)]
pub struct PublicBuild {
    pub name: String,
    pub handle: String,
    pub description: String,
    pub stage: String,
    pub parts: Vec<(String, String)>,
}
pub fn shared(db: &Connection, token: &str) -> Result<Option<PublicBuild>> {
    let Some(mut build)=db.query_row("SELECT name,username,description,stage FROM builds JOIN users ON users.id=owner WHERE share=?",[token],|r|Ok(PublicBuild{name:r.get(0)?,handle:r.get(1)?,description:r.get(2)?,stage:r.get(3)?,parts:vec![]})).optional()? else{return Ok(None)};
    build.parts=db.prepare("SELECT category,model FROM builds b JOIN assignments a ON b.owner=a.owner AND b.id=a.build JOIN items i ON i.owner=a.owner AND i.id=a.item WHERE share=? ORDER BY category,model")?.query_map([token],|r|Ok((r.get(0)?,r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok(Some(build))
}
pub fn mutate(db: &Connection, user: i64, f: &Form, cfg: &Config) -> Result<String> {
    Ok(write(db, user, f, cfg)?.0)
}
// Return the generated primary key alongside the browser redirect for batch inserts.
pub(crate) fn write(
    db: &Connection,
    user: i64,
    f: &Form,
    cfg: &Config,
) -> Result<(String, String)> {
    let action = value(f, "action");
    cfg.quotas.check(db, user, action)?;
    let key = value(f, "id");
    let item = value(f, "item");
    let name = value(f, "name");
    let note = value(f, "note");
    let description = value(f, "description");
    let model = value(f, "model");
    let category = value(f, "category");
    let stage = value(f, "stage");
    let acquisition = value(f, "acquisition");
    let cost = price(value(f, "cost"))?;
    let new = id();
    let unavailable =
        "Record unavailable. Detach assigned parts or empty the acquisition before deleting it.";
    require(
        note.len() <= 8000 && description.len() <= 2000 && model.len() <= 160 && name.len() <= 100,
        "Text exceeds field limit.",
    )?;
    let mut dest = format!("/builds/{key}");
    let n=match action{
"add_build"|"edit_build"=>{
require(!name.is_empty()&&STAGES.contains(&stage),"Choose a name and build stage.")?;
if action=="add_build"{dest=format!("/builds/{new}");db.execute("INSERT INTO builds(owner,id,name,stage,description) VALUES(?,?,?,?,?)",params![user,new,name,stage,description])?}
else{db.execute("UPDATE builds SET name=?,stage=?,description=? WHERE owner=? AND id=?",params![name,stage,description,user,key])?}}
"delete_build"=>{dest="/builds".into();db.execute("DELETE FROM builds WHERE owner=? AND id=?",params![user,key])?}
"publish"|"share"|"unshare"=>crate::community::visibility(db,user,key,action)?,
"assign"=>db.execute("INSERT OR IGNORE INTO assignments SELECT i.owner,i.id,b.id FROM items i JOIN builds b ON b.owner=i.owner WHERE i.owner=? AND i.id=? AND b.id=?",params![user,item,key])?,
"detach"=>db.execute("DELETE FROM assignments WHERE owner=? AND item=? AND build=?",params![user,item,key])?,
"add_bundle"|"edit_bundle"=>{dest="/acquisitions".into();require(!name.is_empty(),"Enter an acquisition name.")?;
if action=="add_bundle"{db.execute("INSERT INTO acquisitions VALUES(?,?,?,?,?)",params![user,new,name,cost,note])?}else{db.execute("UPDATE acquisitions SET name=?,cost=?,note=? WHERE owner=? AND id=?",params![name,cost,note,user,key])?}}
"delete_bundle"=>{dest="/acquisitions".into();db.execute("DELETE FROM acquisitions WHERE owner=?1 AND id=?2 AND NOT EXISTS(SELECT 1 FROM items WHERE owner=?1 AND acquisition=?2)",params![user,key])?}
"add_item"|"edit_item"=>{dest="/inventory".into();require(!model.is_empty()&&cfg.categories.iter().any(|c|c==category),"Enter a model and select a category.")?;
if !acquisition.is_empty(){require(cost.is_none(),"Leave unit cost blank for a bundled part.")?;require(db.query_row("SELECT EXISTS(SELECT 1 FROM acquisitions WHERE owner=? AND id=?)",params![user,acquisition],|r|r.get(0))?,unavailable)?}
if action=="add_item"{db.execute("INSERT INTO items VALUES(?,?,?,?,?,?,nullif(?,''))",params![user,new,model,category,cost,note,acquisition])?}else{db.execute("UPDATE items SET model=?,category=?,cost=?,note=?,acquisition=nullif(?,'') WHERE owner=? AND id=?",params![model,category,cost,note,acquisition,user,key])?}}
"delete_item"=>{dest="/inventory".into();db.execute("DELETE FROM items WHERE owner=?1 AND id=?2 AND NOT EXISTS(SELECT 1 FROM assignments WHERE owner=?1 AND item=?2)",params![user,key])?}
_=>return Err(Problem("Unknown action.").into())};
    require(n == 1, unavailable)?;
    Ok((dest, new))
}

/// Readiness must never initialize a missing or unrelated database.
pub fn ready(cfg: &Config, full: bool) -> Result<()> {
    let db =
        Connection::open_with_flags(&cfg.database, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(std::time::Duration::from_secs(2))?;
    ensure!(
        db.query_row("PRAGMA application_id", [], |r| r.get::<_, i64>(0))? == 1396920882,
        "Wrong database"
    );
    ensure!(
        db.query_row("SELECT currency FROM settings", [], |r| r
            .get::<_, String>(0))?
            == cfg.currency,
        "Currency mismatch"
    );
    db.prepare("SELECT u.id FROM users u LEFT JOIN sessions s ON u.id=s.owner LEFT JOIN admins a ON u.id=a.owner LEFT JOIN publications p ON u.id=p.owner LIMIT 1")?;
    if full {
        ensure!(
            db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? == "ok",
            "Integrity check failed"
        );
        ensure!(
            !db.prepare("PRAGMA foreign_key_check")?.exists([])?,
            "Foreign key check failed"
        );
    }
    Ok(())
}
