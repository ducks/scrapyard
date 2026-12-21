use crate::{model::*, store};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

/// Called in the same immediate transaction as the token change.
pub fn visibility(db: &Connection, user: i64, key: &str, action: &str) -> Result<usize> {
    let Some((name, existing)) = db
        .query_row(
            "SELECT name,share FROM builds WHERE owner=? AND id=?",
            params![user, key],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
        )
        .optional()?
    else {
        return Ok(0);
    };
    let slug: Option<String> = db
        .query_row(
            "SELECT slug FROM publications WHERE owner=? AND build=?",
            params![user, key],
            |r| r.get(0),
        )
        .optional()?;
    if action == "publish" && slug.is_none() {
        let base = name
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let base = if base.is_empty() { "build" } else { &base };
        let mut slug = base.to_owned();
        let mut n = 1;
        while db.query_row(
            "SELECT EXISTS(SELECT 1 FROM publications WHERE owner=? AND slug=?)",
            params![user, slug],
            |r| r.get::<_, bool>(0),
        )? {
            n += 1;
            slug = format!("{base}-{n}");
        }
        db.execute(
            "INSERT INTO publications(owner,build,slug,listed) VALUES(?,?,?,1)",
            params![user, key, slug],
        )?;
    } else {
        db.execute("UPDATE publications SET listed=?1,published=unixepoch() WHERE owner=?2 AND build=?3 AND listed<>?1",params![action=="publish",user,key])?;
    }
    let token = match action {
        "publish" => Some(existing.unwrap_or_else(id)),
        "share" => Some(id()),
        _ => None,
    };
    Ok(db.execute(
        "UPDATE builds SET share=? WHERE owner=? AND id=?",
        params![token, user, key],
    )?)
}

#[derive(Default)]
pub struct Card {
    pub handle: String,
    pub slug: String,
    pub name: String,
    pub stage: String,
    pub units: i64,
}
pub const LISTED: &str = "FROM publications p JOIN users u ON u.id=p.owner JOIN builds b ON b.owner=p.owner AND b.id=p.build WHERE p.listed=1 AND b.share IS NOT NULL";
pub fn cards(db: &Connection, handle: &str) -> Result<Vec<Card>> {
    let sql = format!(
        "SELECT u.username,p.slug,b.name,b.stage,(SELECT count(*) FROM assignments WHERE owner=p.owner AND build=p.build) {LISTED} AND u.username=? ORDER BY p.published DESC,p.rowid DESC"
    );
    Ok(db
        .prepare(&sql)?
        .query_map([handle], |r| {
            Ok(Card {
                handle: r.get(0)?,
                slug: r.get(1)?,
                name: r.get(2)?,
                stage: r.get(3)?,
                units: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}
pub fn detail(db: &Connection, handle: &str, slug: &str) -> Result<Option<store::PublicBuild>> {
    let token: Option<String> = db
        .query_row(
            &format!("SELECT b.share {LISTED} AND u.username=? AND p.slug=?"),
            params![handle, slug],
            |r| r.get(0),
        )
        .optional()?;
    match token {
        Some(t) => store::shared(db, &t),
        None => Ok(None),
    }
}
