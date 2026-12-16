use crate::{
    compatibility::{self, Finding},
    model::*,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub budget: Money,
    pub workload: String,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub min_ram_gib: Option<u32>,
    #[serde(default)]
    pub min_vram_gib: Option<u32>,
    #[serde(default)]
    pub max_power_w: Option<u32>,
}
impl Request {
    pub fn validate(&self) -> Result<()> {
        self.budget.validate()?;
        ensure!(!self.workload.is_empty(), "workload required");
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bom {
    pub component_id: String,
    pub origin: String,
    pub source_id: String,
    pub quantity: u32,
    pub acquisition_minor: i64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub bom: Vec<Bom>,
    pub acquisition: Money,
    pub missing: Vec<Kind>,
    pub findings: Vec<Finding>,
    pub status: Status,
    pub cores: Option<u64>,
    pub ram_gib: Option<u64>,
    pub vram_gib: Option<u64>,
    pub storage_gib: Option<u64>,
    pub estimated_power_w: Option<u64>,
    pub requirements_met: bool,
    pub assembly_order: Vec<String>,
    pub tradeoffs: Vec<String>,
    pub upgrade_path: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub candidates: Vec<Candidate>,
    pub searched: usize,
    pub truncated: bool,
    pub exclusions: Vec<String>,
    pub scope: String,
}
#[derive(Clone)]
struct Choice {
    bom: Vec<Bom>,
}
pub fn plan(b: &Bundle, cfg: &Config, r: &Request) -> Result<Plan> {
    r.validate()?;
    ensure!(
        r.budget.currency == cfg.currency,
        "request currency differs from configured currency"
    );
    let profile = cfg
        .workloads
        .get(&r.workload)
        .context("unknown workload; configure it in the TOML file")?;
    let components: BTreeMap<_, _> = b.components.iter().map(|c| (c.id.clone(), c)).collect();
    let mut options: BTreeMap<Kind, Vec<Choice>> = BTreeMap::new();
    let mut exclusions = vec![];
    for i in &b.inventory {
        if i.state != State::Available || i.system.is_some() {
            continue;
        }
        let c = components
            .get(&i.component_id)
            .context("inventory component missing")?;
        options.entry(c.kind).or_default().push(Choice {
            bom: vec![Bom {
                component_id: c.id.clone(),
                origin: "inventory".into(),
                source_id: i.id.clone(),
                quantity: 1,
                acquisition_minor: 0,
            }],
        });
    }
    for l in &b.listings {
        let reason = if !l.state.prospective() {
            Some("not available for acquisition")
        } else if l.duplicate_of.is_some() {
            Some("marked duplicate")
        } else if !matches!(
            l.price_kind,
            PriceKind::Fixed | PriceKind::Asking | PriceKind::Negotiated
        ) {
            Some("not a purchasable price")
        } else if l.verified_at.is_none() {
            Some("availability has never been verified")
        } else if l.component_id.is_none() {
            Some("component unidentified")
        } else if l.price.is_none() || l.shipping.is_none() {
            Some("price or shipping unknown")
        } else if !l.missing.is_empty() {
            Some("advertised missing parts; resolve before planning")
        } else if r.location.as_ref().is_some_and(|loc| {
            l.location
                .as_ref()
                .is_none_or(|v| !v.to_lowercase().contains(&loc.to_lowercase()))
        }) {
            Some("outside requested location filter")
        } else {
            None
        };
        if let Some(reason) = reason {
            exclusions.push(format!("{}: {reason}", l.id));
            continue;
        }
        let c = components
            .get(l.component_id.as_ref().unwrap())
            .context("listing component missing")?;
        let price = l.price.as_ref().unwrap();
        let ship = l.shipping.as_ref().unwrap();
        if price.currency != r.budget.currency || ship.currency != r.budget.currency {
            exclusions.push(format!("{}: currency mismatch", l.id));
            continue;
        }
        let max = if c.kind == Kind::Memory {
            l.quantity.min(16)
        } else {
            1
        };
        for quantity in 1..=max {
            options.entry(c.kind).or_default().push(Choice {
                bom: vec![Bom {
                    component_id: c.id.clone(),
                    origin: "listing".into(),
                    source_id: l.id.clone(),
                    quantity,
                    acquisition_minor: price.minor * i64::from(quantity) + ship.minor,
                }],
            });
        }
    }
    // Reuse homogeneous owned DIMMs as a bank; combine that bank with a purchasable bank.
    let mem = options.entry(Kind::Memory).or_default();
    let originals = mem.clone();
    let mut groups: BTreeMap<String, Vec<Bom>> = BTreeMap::new();
    for choice in &originals {
        let x = &choice.bom[0];
        if x.origin == "inventory" {
            groups
                .entry(x.component_id.clone())
                .or_default()
                .push(x.clone());
        }
    }
    for (component, owned) in groups {
        for n in 1..=owned.len().min(16) {
            let bank = owned[..n].to_vec();
            if n > 1 {
                mem.push(Choice { bom: bank.clone() });
            }
            for choice in &originals {
                let x = &choice.bom[0];
                if x.origin == "listing"
                    && x.component_id == component
                    && n + x.quantity as usize <= 16
                {
                    let mut combined = bank.clone();
                    combined.extend(choice.bom.clone());
                    mem.push(Choice { bom: combined });
                }
            }
        }
    }
    let mut kinds = compatibility::ESSENTIAL.to_vec();
    if r.min_vram_gib.unwrap_or(0).max(profile.min_vram_gib) > 0 {
        kinds.push(Kind::Gpu);
    }
    let choices: Vec<Vec<Choice>> = kinds
        .iter()
        .map(|k| {
            let mut v = options.remove(k).unwrap_or_default();
            v.sort_by_key(|c| {
                (
                    c.bom.iter().map(|b| b.acquisition_minor).sum::<i64>(),
                    c.bom[0].source_id.clone(),
                    c.bom[0].quantity,
                )
            });
            v.push(Choice { bom: vec![] });
            v
        })
        .collect();
    let mut search = Search {
        cfg,
        r,
        profile,
        components,
        searched: 0,
        truncated: false,
        best: vec![],
    };
    search.visit(&choices, 0, &mut vec![], 0);
    Ok(Plan{candidates:search.best,searched:search.searched,truncated:search.truncated,exclusions,scope:"Single-machine bounded search; homogeneous DIMM banks, one CPU/GPU/storage device. Costs include entered shipping, exclude unentered tax/travel. No global-minimum guarantee. Reconfirm seller availability.".into()})
}
struct Search<'a> {
    cfg: &'a Config,
    r: &'a Request,
    profile: &'a Workload,
    components: BTreeMap<String, &'a Component>,
    searched: usize,
    truncated: bool,
    best: Vec<Candidate>,
}
impl Search<'_> {
    fn visit(&mut self, choices: &[Vec<Choice>], depth: usize, bom: &mut Vec<Bom>, cost: i64) {
        if self.searched >= self.cfg.search_limit {
            self.truncated = true;
            return;
        }
        if depth == choices.len() {
            self.searched += 1;
            if bom.is_empty() {
                return;
            }
            let parts: Vec<_> = bom
                .iter()
                .flat_map(|x| {
                    std::iter::repeat_n(self.components[&x.component_id], x.quantity as usize)
                })
                .collect();
            let findings = compatibility::validate(&parts);
            if compatibility::aggregate(&findings) == Status::Incompatible {
                return;
            }
            let sum = |kind: Kind, f: fn(&Specs) -> Option<u32>| -> Option<u64> {
                parts
                    .iter()
                    .filter(|p| p.kind == kind)
                    .map(|p| f(&p.specs).map(u64::from))
                    .sum()
            };
            let cores = sum(Kind::Cpu, |s| s.cores);
            let ram = sum(Kind::Memory, |s| s.capacity_gib);
            let vram = sum(Kind::Gpu, |s| s.vram_gib);
            let storage = sum(Kind::Storage, |s| s.capacity_gib);
            let power: Option<u64> = parts
                .iter()
                .filter(|p| p.kind != Kind::Psu && p.kind != Kind::Case)
                .map(|p| p.specs.power_w.map(u64::from))
                .sum();
            let mut missing: Vec<_> = compatibility::ESSENTIAL
                .iter()
                .filter(|k| !parts.iter().any(|p| p.kind == **k))
                .copied()
                .collect();
            if self
                .r
                .min_vram_gib
                .unwrap_or(0)
                .max(self.profile.min_vram_gib)
                > 0
                && !parts.iter().any(|p| p.kind == Kind::Gpu)
            {
                missing.push(Kind::Gpu);
            }
            let meets = cores.is_some_and(|n| n >= u64::from(self.profile.min_cores))
                && ram.is_some_and(|n| {
                    n >= u64::from(
                        self.r
                            .min_ram_gib
                            .unwrap_or(0)
                            .max(self.profile.min_ram_gib),
                    )
                })
                && vram.is_some_and(|n| {
                    n >= u64::from(
                        self.r
                            .min_vram_gib
                            .unwrap_or(0)
                            .max(self.profile.min_vram_gib),
                    )
                })
                && storage.is_some_and(|n| n >= u64::from(self.profile.min_storage_gib))
                && self
                    .r
                    .max_power_w
                    .is_none_or(|max| power.is_some_and(|w| w <= u64::from(max)))
                && missing.is_empty();
            if self
                .r
                .max_power_w
                .is_some_and(|max| power.is_some_and(|p| p > u64::from(max)))
            {
                return;
            }
            let mut tradeoffs=vec!["Capacity estimates use entered specifications; benchmark performance, noise, tax and travel cost are unknown.".into()];
            if !meets {
                tradeoffs.push(
                    "This is an incomplete or under-capacity path, not a workload-ready build."
                        .into(),
                );
            }
            let reused = bom
                .iter()
                .filter(|b| b.origin == "inventory")
                .map(|b| b.quantity)
                .sum::<u32>();
            tradeoffs.push(format!("Reuses {reused} owned units; original purchase costs are sunk costs, not new acquisition costs."));
            let c=Candidate{bom:bom.clone(),acquisition:Money{minor:cost,currency:self.r.budget.currency.clone()},missing,findings:findings.clone(),status:compatibility::aggregate(&findings),cores,ram_gib:ram,vram_gib:vram,storage_gib:storage,estimated_power_w:power,requirements_met:meets,assembly_order:vec!["Verify all warnings and obtain missing parts".into(),"Bench-test board, CPU, cooler and memory".into(),"Mount PSU, board and drives with correct standoffs".into(),"Connect power, storage, fans and network; verify pinouts".into(),"Boot diagnostics, test memory/storage, measure power and install OS".into()],tradeoffs,upgrade_path:"Verify spare DIMM slots, CPU/BIOS matrix, PCIe lanes and PSU headroom before choosing upgrades.".into()};
            self.best.push(c);
            self.best
                .sort_by_key(|c| (!c.requirements_met, c.missing.len(), c.acquisition.minor));
            self.best.truncate(self.cfg.candidate_limit);
            return;
        }
        for choice in &choices[depth] {
            let add = choice.bom.iter().map(|b| b.acquisition_minor).sum::<i64>();
            if cost + add > self.r.budget.minor {
                continue;
            }
            // Cross-posts must be marked explicitly; no source appears twice in a selected option.
            let len = bom.len();
            bom.extend(choice.bom.clone());
            self.visit(choices, depth + 1, bom, cost + add);
            bom.truncate(len);
            if self.truncated {
                break;
            }
        }
    }
}
