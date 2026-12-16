use crate::model::*;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;
pub struct Store {
    conn: Connection,
}
impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }
    pub fn memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }
    fn from_connection(mut conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let v: u32 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        ensure!(v <= 1, "database is newer than this Scrapyard version");
        if v == 0 {
            tx.execute_batch(include_str!("../migrations/001_initial.sql"))?;
            tx.execute_batch("PRAGMA user_version=1")?;
        }
        tx.commit()?;
        Ok(Self { conn })
    }
    fn rows<T: DeserializeOwned>(&self, table: &str) -> Result<Vec<T>> {
        let mut s = self
            .conn
            .prepare(&format!("SELECT payload FROM {table} ORDER BY id"))?;
        let rows = s.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
    }
    pub fn export(&mut self) -> Result<Bundle> {
        // One read transaction prevents a mixed-time backup across concurrent writers.
        self.conn.execute_batch("BEGIN")?;
        let result = (|| {
            Ok(Bundle {
                schema_version: 1,
                components: self.rows("components")?,
                listings: self.rows("listings")?,
                inventory: self.rows("inventory")?,
                events: self.rows("events")?,
                offers: self.rows("offers")?,
                snapshots: self.rows("snapshots")?,
                builds: self.rows("builds")?,
            })
        })();
        self.conn.execute_batch("ROLLBACK")?;
        result
    }
    pub fn import(&mut self, b: &Bundle) -> Result<()> {
        b.validate()?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for c in &b.components {
            insert(&tx, "components", &c.id, c, None, None)?;
        }
        for l in &b.listings {
            insert(
                &tx,
                "listings",
                &l.id,
                l,
                l.component_id.as_deref(),
                Some(&l.url),
            )?;
        }
        for l in &b.listings {
            if let Some(d) = &l.duplicate_of {
                ensure!(exists(&tx, "listings", d)?, "duplicate reference missing");
            }
        }
        for i in &b.inventory {
            insert(
                &tx,
                "inventory",
                &i.id,
                i,
                Some(&i.component_id),
                i.listing_id.as_deref(),
            )?;
        }
        for e in &b.events {
            insert(&tx, "events", &e.id, e, Some(&e.listing_id), None)?;
        }
        for o in &b.offers {
            insert(&tx, "offers", &o.id, o, Some(&o.listing_id), None)?;
        }
        for s in &b.snapshots {
            insert(&tx, "snapshots", &s.id, s, Some(&s.listing.id), None)?;
        }
        for s in &b.builds {
            for item in &s.candidate.bom {
                ensure!(
                    exists(&tx, "components", &item.component_id)?,
                    "BOM component missing"
                );
                // A saved BOM is historical: current source identification may have been corrected.
                let table = if item.origin == "inventory" {
                    "inventory"
                } else {
                    "listings"
                };
                ensure!(exists(&tx, table, &item.source_id)?, "BOM source missing");
            }
            insert(&tx, "builds", &s.id, s, None, None)?;
        }
        // First ingestion captures the original advertisement even without a history in the file.
        for l in &b.listings {
            let count: i64 = tx.query_row(
                "SELECT count(*) FROM snapshots WHERE listing_id=?",
                [&l.id],
                |r| r.get(0),
            )?;
            if count == 0 {
                let snap = Snapshot {
                    id: id(),
                    at: now(),
                    listing: l.clone(),
                };
                insert(&tx, "snapshots", &snap.id, &snap, Some(&l.id), None)?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn listing(&self, id: &str) -> Result<Listing> {
        get(&self.conn, "listings", id)
    }
    pub fn transition(&mut self, id: &str, next: State, note: String) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut l: Listing = get(&tx, "listings", id)?;
        ensure!(
            l.state.can_transition(next),
            "invalid lifecycle transition {:?} → {:?}",
            l.state,
            next
        );
        l.state = next;
        let event = Event {
            id: crate::model::id(),
            listing_id: id.into(),
            at: now(),
            state: next,
            note,
        };
        insert(&tx, "events", &event.id, &event, Some(id), None)?;
        update_listing(&tx, &l)?;
        tx.commit()?;
        Ok(())
    }
    pub fn record_offer(
        &mut self,
        listing_id: &str,
        amount: Money,
        response: Option<String>,
    ) -> Result<Offer> {
        amount.validate()?;
        let l = self.listing(listing_id)?;
        if let Some(p) = &l.price {
            ensure!(
                p.currency == amount.currency,
                "offer currency differs from listing"
            );
        }
        let o = Offer {
            id: id(),
            listing_id: listing_id.into(),
            at: now(),
            amount,
            response,
        };
        let tx = self.conn.transaction()?;
        insert(&tx, "offers", &o.id, &o, Some(listing_id), None)?;
        tx.commit()?;
        Ok(o)
    }
    pub fn revise_listing(&mut self, l: Listing) -> Result<()> {
        l.validate()?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let old: Listing = get(&tx, "listings", &l.id)?;
        ensure!(
            old.state == l.state,
            "use a lifecycle transition to change state"
        );
        if let Some(d) = &l.duplicate_of {
            ensure!(exists(&tx, "listings", d)?, "duplicate reference missing");
        }
        update_listing(&tx, &l)?;
        tx.commit()?;
        Ok(())
    }
    pub fn revise_component(&mut self, c: Component) -> Result<()> {
        c.validate()?;
        ensure!(
            exists(&self.conn, "components", &c.id)?,
            "component not found"
        );
        self.conn.execute(
            "UPDATE components SET payload=? WHERE id=?",
            params![serde_json::to_string(&c)?, c.id],
        )?;
        Ok(())
    }
    pub fn revise_inventory(&mut self, i: Inventory) -> Result<()> {
        i.validate()?;
        ensure!(
            exists(&self.conn, "inventory", &i.id)?,
            "inventory not found"
        );
        self.conn.execute(
            "UPDATE inventory SET component_id=?,listing_id=?,payload=? WHERE id=?",
            params![
                i.component_id,
                i.listing_id,
                serde_json::to_string(&i)?,
                i.id
            ],
        )?;
        Ok(())
    }
}
fn update_listing(conn: &Connection, l: &Listing) -> Result<()> {
    conn.execute(
        "UPDATE listings SET component_id=?,url=?,payload=? WHERE id=?",
        params![l.component_id, l.url, serde_json::to_string(l)?, l.id],
    )?;
    let s = Snapshot {
        id: id(),
        at: now(),
        listing: l.clone(),
    };
    insert(conn, "snapshots", &s.id, &s, Some(&l.id), None)?;
    Ok(())
}
fn exists(conn: &Connection, table: &str, id: &str) -> Result<bool> {
    Ok(conn
        .query_row(&format!("SELECT 1 FROM {table} WHERE id=?"), [id], |r| {
            r.get::<_, i64>(0)
        })
        .optional()?
        .is_some())
}
fn get<T: DeserializeOwned>(conn: &Connection, table: &str, id: &str) -> Result<T> {
    let s: String = conn
        .query_row(
            &format!("SELECT payload FROM {table} WHERE id=?"),
            [id],
            |r| r.get(0),
        )
        .optional()?
        .context("record not found")?;
    Ok(serde_json::from_str(&s)?)
}
fn insert<T: Serialize>(
    conn: &Connection,
    table: &str,
    id: &str,
    value: &T,
    a: Option<&str>,
    b: Option<&str>,
) -> Result<()> {
    let data = serde_json::to_string(value)?;
    let old: Option<String> = conn
        .query_row(
            &format!("SELECT payload FROM {table} WHERE id=?"),
            [id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(old) = old {
        ensure!(
            serde_json::from_str::<serde_json::Value>(&old)?
                == serde_json::from_str::<serde_json::Value>(&data)?,
            "conflicting {table} ID {id}; use explicit edit"
        );
        return Ok(());
    }
    match table {
        "listings" => conn.execute(
            "INSERT INTO listings(id,component_id,url,payload) VALUES(?,?,?,?)",
            params![id, a, b, data],
        )?,
        "inventory" => conn.execute(
            "INSERT INTO inventory(id,component_id,listing_id,payload) VALUES(?,?,?,?)",
            params![id, a, b, data],
        )?,
        "events" | "offers" | "snapshots" => conn.execute(
            &format!("INSERT INTO {table}(id,listing_id,payload) VALUES(?,?,?)"),
            params![id, a, data],
        )?,
        _ => conn.execute(
            &format!("INSERT INTO {table}(id,payload) VALUES(?,?)"),
            params![id, data],
        )?,
    };
    Ok(())
}
