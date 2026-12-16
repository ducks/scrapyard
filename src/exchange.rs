use crate::model::Bundle;
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize)]
struct Row {
    entity: String,
    id: String,
    payload: String,
}
pub fn decode(text: &str, format: &str) -> Result<Bundle> {
    let b = match format {
        "json" => serde_json::from_str(text)?,
        "yaml" | "yml" => serde_yaml::from_str(text)?,
        "csv" => {
            let mut b = Bundle::default();
            let mut version = false;
            for r in csv::Reader::from_reader(text.as_bytes()).deserialize::<Row>() {
                let r = r?;
                let v: serde_json::Value = serde_json::from_str(&r.payload)?;
                if r.entity != "schema_version" {
                    ensure!(
                        v.get("id").and_then(|v| v.as_str()) == Some(&r.id),
                        "CSV ID differs from payload"
                    );
                }
                match r.entity.as_str() {
                    "schema_version" => {
                        ensure!(!version, "duplicate CSV schema version");
                        b.schema_version = serde_json::from_value(v)?;
                        version = true;
                    }
                    "component" => b.components.push(serde_json::from_value(v)?),
                    "listing" => b.listings.push(serde_json::from_value(v)?),
                    "inventory" => b.inventory.push(serde_json::from_value(v)?),
                    "event" => b.events.push(serde_json::from_value(v)?),
                    "offer" => b.offers.push(serde_json::from_value(v)?),
                    "snapshot" => b.snapshots.push(serde_json::from_value(v)?),
                    "build" => b.builds.push(serde_json::from_value(v)?),
                    _ => bail!("unknown CSV entity"),
                }
            }
            ensure!(version, "CSV needs schema_version row");
            b
        }
        _ => bail!("format must be json, yaml or csv"),
    };
    b.validate()?;
    Ok(b)
}
pub fn encode(b: &Bundle, format: &str) -> Result<String> {
    match format {
        "json" => Ok(serde_json::to_string_pretty(b)?),
        "yaml" | "yml" => Ok(serde_yaml::to_string(b)?),
        "csv" => {
            let mut w = csv::Writer::from_writer(Vec::new());
            w.serialize(Row {
                entity: "schema_version".into(),
                id: "schema".into(),
                payload: b.schema_version.to_string(),
            })?;
            macro_rules! rows {
                ($field:ident,$kind:literal) => {
                    for v in &b.$field {
                        w.serialize(Row {
                            entity: $kind.into(),
                            id: v.id.clone(),
                            payload: serde_json::to_string(v)?,
                        })?;
                    }
                };
            }
            rows!(components, "component");
            rows!(listings, "listing");
            rows!(inventory, "inventory");
            rows!(events, "event");
            rows!(offers, "offer");
            rows!(snapshots, "snapshot");
            rows!(builds, "build");
            Ok(String::from_utf8(w.into_inner()?)?)
        }
        _ => bail!("format must be json, yaml or csv"),
    }
}
