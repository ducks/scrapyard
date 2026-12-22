use crate::{model::*, store};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

/// Called in the same immediate transaction as the token change.
pub fn visibility(db: &Connection, user: i64, key: &str, action: &str) -> Result<usize> {
    if action != "unshare" {
        require(
            !db.query_row(
                "SELECT EXISTS(SELECT 1 FROM hidden WHERE owner=? AND build=?)",
                params![user, key],
                |r| r.get::<_, bool>(0),
            )?,
            "Sharing disabled by a moderator.",
        )?;
    }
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
        .query_map([handle], card)?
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

#[derive(Default)]
pub struct Search {
    pub query: String,
    pub previous: String,
    pub next: String,
    pub featured: Vec<(String, i64)>,
}
impl Search {
    pub fn browse(&mut self, db: &Connection, uri: &axum::http::Uri) -> Result<Vec<Card>> {
        let home = uri.path() == "/";
        let mut page = 1u32;
        if !home {
            for (key, v) in url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes()) {
                match key.as_ref() {
                    "q" => self.query = v.trim().chars().take(100).collect(),
                    "page" => page = v.parse::<u32>().unwrap_or(1).clamp(1, 1_000_000),
                    _ => {}
                }
            }
        }
        let limit = if home { 4 } else { 20 };
        let sql=format!("SELECT u.username,p.slug,b.name,b.stage,
            (SELECT count(*) FROM assignments WHERE owner=p.owner AND build=p.build)
            {LISTED} AND (?1='' OR instr(lower(u.username||' '||b.name||' '||b.stage||' '||b.description),lower(?1))
            OR EXISTS(SELECT 1 FROM assignments a JOIN items i ON i.owner=a.owner AND i.id=a.item
                WHERE a.owner=p.owner AND a.build=p.build AND instr(lower(i.category||' '||i.model),lower(?1))))
            ORDER BY p.published DESC,p.rowid DESC LIMIT ?2 OFFSET ?3");
        let mut rows = db
            .prepare(&sql)?
            .query_map(params![self.query, limit + 1, (page - 1) * limit], card)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let link = |n: u32| {
            format!(
                "/explore?{}",
                url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("q", &self.query)
                    .append_pair("page", &n.to_string())
                    .finish()
            )
        };
        if page > 1 {
            self.previous = link(page - 1);
        }
        if rows.len() > limit as usize {
            rows.pop();
            if !home {
                self.next = link(page + 1);
            }
        }
        if home {
            let sql=format!("SELECT i.model,count(*) FROM assignments a JOIN items i ON i.owner=a.owner AND i.id=a.item
                WHERE EXISTS(SELECT 1 {LISTED} AND p.owner=a.owner AND p.build=a.build)
                GROUP BY i.model ORDER BY count(*) DESC,i.model LIMIT 5");
            self.featured = db
                .prepare(&sql)?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
        }
        Ok(rows)
    }
}

fn card(r: &rusqlite::Row<'_>) -> rusqlite::Result<Card> {
    Ok(Card {
        handle: r.get(0)?,
        slug: r.get(1)?,
        name: r.get(2)?,
        stage: r.get(3)?,
        units: r.get(4)?,
    })
}
