//! Provider-neutral boundaries. Implementations return evidence/proposals, never purchase authority.
use crate::{model::*, planner};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
pub trait DiscoveryProvider {
    fn name(&self) -> &str;
    fn discover(&self, query: &str) -> Result<Vec<Listing>>;
}
pub trait PlanningAgent {
    fn propose(&self, request: &str, context: &Bundle) -> Result<AgentProposal>;
}
pub struct AgentProposal {
    pub request: planner::Request,
    pub evidence: Vec<Evidence>,
    pub ambiguities: Vec<String>,
}
pub fn duplicate_candidates(b: &Bundle) -> Value {
    let mut pairs = vec![];
    for (i, a) in b.listings.iter().enumerate() {
        for c in b.listings.iter().skip(i + 1) {
            if a.component_id.is_some()
                && a.component_id == c.component_id
                && a.seller.is_some()
                && a.seller == c.seller
                && a.location == c.location
            {
                pairs.push(json!({"listing_ids":[a.id,c.id],"confidence":"possible","reason":"same component, seller and location; confirm before marking duplicate"}));
            }
        }
    }
    json!(pairs)
}
/// Read-only MCP over newline-delimited stdio JSON-RPC. stdout is protocol-only.
pub fn mcp<R: BufRead, W: Write>(
    input: R,
    mut output: W,
    store: &mut crate::store::Store,
    cfg: &Config,
) -> Result<()> {
    for line in input.lines() {
        let line = line?;
        ensure!(line.len() <= 2_000_000, "MCP message exceeds limit");
        let response = match serde_json::from_str::<Value>(&line) {
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
            Ok(v) => rpc(&v, store, cfg),
        };
        if let Some(r) = response {
            writeln!(output, "{}", r)?;
            output.flush()?;
        }
    }
    Ok(())
}
pub fn rpc(v: &Value, store: &mut crate::store::Store, cfg: &Config) -> Option<Value> {
    let id = v.get("id")?.clone();
    let result: Result<Value> = (|| {
        ensure!(v["jsonrpc"] == "2.0", "invalid JSON-RPC version");
        match v["method"].as_str().unwrap_or("") {
            "initialize" => Ok(
                json!({"protocolVersion":"2024-11-05","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"scrapyard","version":env!("CARGO_PKG_VERSION")}}),
            ),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools":[
                {"name":"inventory_list","description":"Read owned inventory","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
                {"name":"discover","description":"Search locally recorded listings; no remote calls","inputSchema":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"],"additionalProperties":false}},
                {"name":"build_validate","description":"Validate an explicit list of catalog component IDs; repeat DIMM IDs for quantity","inputSchema":{"type":"object","properties":{"component_ids":{"type":"array","items":{"type":"string"},"maxItems":256}},"required":["component_ids"],"additionalProperties":false}},
                {"name":"build_plan","description":"Plan using inventory and locally recorded listings","inputSchema":{"type":"object","properties":{"budget_minor":{"type":"integer","minimum":0},"workload":{"type":"string"}},"required":["budget_minor","workload"],"additionalProperties":false}},
                {"name":"prices_history","description":"Read captured prices, preserving price kinds and shipping","inputSchema":{"type":"object","properties":{"component_id":{"type":"string"}},"required":["component_id"],"additionalProperties":false}}
            ]})),
            "tools/call" => {
                let b = store.export()?;
                let a = &v["params"]["arguments"];
                let data: Result<Value> = (|| match v["params"]["name"].as_str().unwrap_or("") {
                    "inventory_list" => Ok(json!(b.inventory)),
                    "discover" => {
                        let q = a["query"]
                            .as_str()
                            .ok_or_else(|| anyhow::anyhow!("query required"))?
                            .to_lowercase();
                        Ok(json!(
                            b.listings
                                .iter()
                                .filter(|l| l.advertised.to_lowercase().contains(&q))
                                .collect::<Vec<_>>()
                        ))
                    }
                    "build_validate" => {
                        let ids: Vec<String> = serde_json::from_value(a["component_ids"].clone())?;
                        ensure!(ids.len() <= 256, "too many components");
                        let parts: Result<Vec<_>> = ids
                            .iter()
                            .map(|id| {
                                b.components
                                    .iter()
                                    .find(|c| c.id == *id)
                                    .ok_or_else(|| anyhow::anyhow!("unknown component {id}"))
                            })
                            .collect();
                        Ok(json!(crate::compatibility::validate(&parts?)))
                    }
                    "build_plan" => {
                        let r = planner::Request {
                            budget: Money {
                                minor: a["budget_minor"]
                                    .as_i64()
                                    .ok_or_else(|| anyhow::anyhow!("budget_minor required"))?,
                                currency: cfg.currency.clone(),
                            },
                            workload: a["workload"]
                                .as_str()
                                .ok_or_else(|| anyhow::anyhow!("workload required"))?
                                .into(),
                            location: None,
                            min_ram_gib: None,
                            min_vram_gib: None,
                            max_power_w: None,
                        };
                        Ok(json!(planner::plan(&b, cfg, &r)?))
                    }
                    "prices_history" => {
                        let id = a["component_id"]
                            .as_str()
                            .ok_or_else(|| anyhow::anyhow!("component_id required"))?;
                        Ok(json!(
                            b.snapshots
                                .iter()
                                .filter(|s| s.listing.component_id.as_deref() == Some(id))
                                .collect::<Vec<_>>()
                        ))
                    }
                    _ => {
                        anyhow::bail!("unknown tool; no mutations or external actions are exposed")
                    }
                })();
                Ok(match data {
                    Ok(d) => {
                        json!({"content":[{"type":"text","text":serde_json::to_string(&d)?}],"isError":false})
                    }
                    Err(e) => {
                        json!({"content":[{"type":"text","text":e.to_string()}],"isError":true})
                    }
                })
            }
            _ => anyhow::bail!("method not found"),
        }
    })();
    Some(match result {
        Ok(r) => json!({"jsonrpc":"2.0","id":id,"result":r}),
        Err(e) => json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":e.to_string()}}),
    })
}
