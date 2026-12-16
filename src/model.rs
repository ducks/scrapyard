use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
macro_rules! enums {
    ($name:ident {$($v:ident),+}) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all="snake_case")]
        pub enum $name {$($v),+}
    };
}
enums!(Kind {
    Cpu,
    Gpu,
    Motherboard,
    Memory,
    Storage,
    Psu,
    Cooler,
    Case,
    NetworkAdapter,
    Switch,
    System,
    Sbc
});
enums!(Quality {
    Measured,
    Advertised,
    Estimated,
    Unknown
});
enums!(PriceKind {
    Fixed,
    Asking,
    Negotiated,
    AuctionBid,
    CompletedSale
});
enums!(State {
    Discovered,
    Watching,
    Contacted,
    Negotiating,
    OfferAccepted,
    PickupScheduled,
    Acquired,
    Testing,
    Available,
    Installed,
    Retired,
    Resold,
    Recycled,
    Unavailable
});
enums!(Status {
    Compatible,
    Incompatible,
    Conditional,
    Unknown
});
impl State {
    pub fn can_transition(self, next: Self) -> bool {
        use State::*;
        if self == next {
            return false;
        }
        matches!(
            (self, next),
            (Discovered, Watching | Contacted | Acquired | Unavailable)
                | (Watching, Contacted | Negotiating | Acquired | Unavailable)
                | (
                    Contacted,
                    Negotiating | OfferAccepted | Acquired | Unavailable
                )
                | (Negotiating, OfferAccepted | Acquired | Unavailable)
                | (OfferAccepted, PickupScheduled | Acquired | Unavailable)
                | (PickupScheduled, Acquired | Unavailable)
                | (Acquired, Testing | Available)
                | (Testing, Available | Retired | Recycled)
                | (Available, Installed | Testing | Retired | Resold | Recycled)
                | (Installed, Available | Retired)
                | (Retired, Testing | Available | Resold | Recycled)
                | (Unavailable, Discovered)
        )
    }
    pub fn prospective(self) -> bool {
        matches!(
            self,
            Self::Discovered
                | Self::Watching
                | Self::Contacted
                | Self::Negotiating
                | Self::OfferAccepted
                | Self::PickupScheduled
        )
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub source: String,
    pub observed_at: String,
    pub quality: Quality,
    pub note: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BiosSupport {
    pub cpu_id: String,
    pub version: String,
    pub supported: bool,
    pub evidence: Evidence,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Specs {
    pub socket: Option<String>,
    pub chipset: Option<String>,
    pub supported_chipsets: Option<Vec<String>>,
    pub bios_supported_cpus: Option<Vec<String>>,
    pub bios_version: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bios_support: Vec<BiosSupport>,
    pub memory_generation: Option<String>,
    pub memory_type: Option<String>,
    pub supported_memory_types: Option<Vec<String>>,
    pub capacity_gib: Option<u32>,
    pub max_memory_gib: Option<u32>,
    pub memory_slots: Option<u32>,
    pub speed_mts: Option<u32>,
    pub max_memory_speed_mts: Option<u32>,
    pub ranks: Option<u32>,
    pub cores: Option<u32>,
    pub threads: Option<u32>,
    pub architecture: Option<String>,
    pub vram_gib: Option<u32>,
    pub power_w: Option<u32>,
    pub psu_w: Option<u32>,
    pub connectors: Option<Vec<String>>,
    pub required_connectors: Option<Vec<String>>,
    pub form_factor: Option<String>,
    pub supported_form_factors: Option<Vec<String>>,
    pub length_mm: Option<u32>,
    pub gpu_clearance_mm: Option<u32>,
    pub height_mm: Option<u32>,
    pub cooler_clearance_mm: Option<u32>,
    pub cooler_sockets: Option<Vec<String>>,
    pub ilm: Option<String>,
    pub cooling: Option<String>,
    pub pcie_generation: Option<u32>,
    pub pcie_lanes: Option<u32>,
    pub pcie_slot_lanes: Option<u32>,
    pub interface: Option<String>,
    pub storage_interfaces: Option<Vec<String>>,
    pub linux_support: Option<bool>,
    pub cuda: Option<bool>,
    pub rocm: Option<bool>,
    pub vulkan: Option<bool>,
    pub instructions: Option<Vec<String>>,
    pub network_mbps: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub id: String,
    pub kind: Kind,
    pub manufacturer: String,
    pub model: String,
    #[serde(default)]
    pub part_number: Option<String>,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub specs: Specs,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    #[serde(default)]
    pub notes: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Money {
    pub minor: i64,
    pub currency: String,
}
impl Money {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.minor >= 0 && self.minor <= 1_000_000_000_000,
            "amount must be between 0 and 1000000000000 minor units"
        );
        ensure!(
            self.currency.len() == 3 && self.currency.bytes().all(|b| b.is_ascii_uppercase()),
            "currency must be three uppercase ASCII letters"
        );
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    pub id: String,
    pub url: String,
    pub source: String,
    #[serde(default)]
    pub component_id: Option<String>,
    #[serde(default)]
    pub seller: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    pub advertised: String,
    #[serde(default)]
    pub condition: Option<String>,
    pub quantity: u32,
    pub price_kind: PriceKind,
    #[serde(default)]
    pub price: Option<Money>,
    #[serde(default)]
    pub shipping: Option<Money>,
    #[serde(default)]
    pub posted_at: Option<String>,
    #[serde(default)]
    pub verified_at: Option<String>,
    #[serde(default)]
    pub missing: Vec<String>,
    pub state: State,
    #[serde(default)]
    pub duplicate_of: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub id: String,
    pub component_id: String,
    #[serde(default)]
    pub serial: Option<String>,
    #[serde(default)]
    pub listing_id: Option<String>,
    #[serde(default)]
    pub acquired_at: Option<String>,
    #[serde(default)]
    pub cost: Option<Money>,
    pub state: State,
    pub location: String,
    #[serde(default)]
    pub system: Option<String>,
    #[serde(default)]
    pub condition: Option<String>,
    #[serde(default)]
    pub warranty: Option<String>,
    #[serde(default)]
    pub tests: Vec<Evidence>,
    #[serde(default)]
    pub repairs: Vec<Evidence>,
    #[serde(default)]
    pub measured_power_w: Option<u32>,
    #[serde(default)]
    pub resale_estimate: Option<Money>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub id: String,
    pub listing_id: String,
    pub at: String,
    pub state: State,
    pub note: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub id: String,
    pub listing_id: String,
    pub at: String,
    pub amount: Money,
    pub response: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub id: String,
    pub at: String,
    pub listing: Listing,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedBuild {
    pub id: String,
    pub created_at: String,
    pub request: crate::planner::Request,
    pub candidate: crate::planner::Candidate,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bundle {
    pub schema_version: u32,
    pub components: Vec<Component>,
    pub listings: Vec<Listing>,
    pub inventory: Vec<Inventory>,
    pub events: Vec<Event>,
    pub offers: Vec<Offer>,
    pub snapshots: Vec<Snapshot>,
    pub builds: Vec<SavedBuild>,
}
impl Default for Bundle {
    fn default() -> Self {
        Self {
            schema_version: 1,
            components: vec![],
            listings: vec![],
            inventory: vec![],
            events: vec![],
            offers: vec![],
            snapshots: vec![],
            builds: vec![],
        }
    }
}
fn timestamp(value: &str) -> Result<()> {
    chrono::DateTime::parse_from_rfc3339(value)?;
    Ok(())
}
fn identity(value: &str) -> Result<()> {
    ensure!(
        !value.trim().is_empty() && value.len() <= 200,
        "ID must have 1–200 characters"
    );
    Ok(())
}
fn evidence(values: &[Evidence]) -> Result<()> {
    for v in values {
        ensure!(!v.source.trim().is_empty(), "evidence needs source");
        timestamp(&v.observed_at)?;
    }
    Ok(())
}
impl Component {
    pub fn validate(&self) -> Result<()> {
        identity(&self.id)?;
        ensure!(!self.model.trim().is_empty(), "model is required");
        evidence(&self.evidence)?;
        for entry in &self.specs.bios_support {
            ensure!(
                self.kind == Kind::Motherboard,
                "BIOS matrix requires a motherboard"
            );
            identity(&entry.cpu_id)?;
            ensure!(!entry.version.trim().is_empty(), "BIOS version required");
            evidence(std::slice::from_ref(&entry.evidence))?;
        }
        if let Some(d) = &self.release_date {
            chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")?;
        }
        Ok(())
    }
}
impl Listing {
    pub fn validate(&self) -> Result<()> {
        identity(&self.id)?;
        let url = url::Url::parse(&self.url)?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none(),
            "listing URL must be HTTP(S) without credentials"
        );
        ensure!(!self.source.trim().is_empty(), "source required");
        ensure!(
            self.quantity > 0 && self.quantity <= 10000,
            "quantity must be 1–10000"
        );
        for m in [&self.price, &self.shipping].into_iter().flatten() {
            m.validate()?;
        }
        if let (Some(a), Some(b)) = (&self.price, &self.shipping) {
            ensure!(a.currency == b.currency, "shipping currency mismatch");
        }
        for t in [&self.posted_at, &self.verified_at].into_iter().flatten() {
            timestamp(t)?;
        }
        ensure!(
            self.duplicate_of.as_ref() != Some(&self.id),
            "listing cannot duplicate itself"
        );
        Ok(())
    }
}
impl Inventory {
    pub fn validate(&self) -> Result<()> {
        identity(&self.id)?;
        ensure!(
            !self.state.prospective() && self.state != State::Unavailable,
            "inventory must represent owned hardware"
        );
        for m in [&self.cost, &self.resale_estimate].into_iter().flatten() {
            m.validate()?;
        }
        if let Some(t) = &self.acquired_at {
            timestamp(t)?;
        }
        evidence(&self.tests)?;
        evidence(&self.repairs)?;
        Ok(())
    }
}
impl Bundle {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.schema_version == 1, "unsupported bundle version");
        for c in &self.components {
            c.validate()?;
        }
        for l in &self.listings {
            l.validate()?;
        }
        for i in &self.inventory {
            i.validate()?;
        }
        for e in &self.events {
            identity(&e.id)?;
            timestamp(&e.at)?;
        }
        for o in &self.offers {
            identity(&o.id)?;
            timestamp(&o.at)?;
            o.amount.validate()?;
        }
        for s in &self.snapshots {
            identity(&s.id)?;
            timestamp(&s.at)?;
            s.listing.validate()?;
        }
        for b in &self.builds {
            identity(&b.id)?;
            timestamp(&b.created_at)?;
            b.request.validate()?;
            b.candidate.acquisition.validate()?;
            ensure!(
                b.candidate.acquisition.currency == b.request.budget.currency
                    && b.candidate.acquisition.minor <= b.request.budget.minor,
                "saved build exceeds budget or mixes currencies"
            );
            ensure!(b.candidate.bom.len() <= 256, "BOM has too many rows");
            let mut total = 0_i64;
            let mut sources = std::collections::BTreeSet::new();
            for item in &b.candidate.bom {
                ensure!(
                    (1..=256).contains(&item.quantity),
                    "BOM quantity out of range"
                );
                ensure!(item.acquisition_minor >= 0, "negative BOM cost");
                ensure!(
                    matches!(item.origin.as_str(), "listing" | "inventory"),
                    "invalid BOM origin"
                );
                ensure!(
                    sources.insert((&item.origin, &item.source_id)),
                    "duplicate BOM source"
                );
                if item.origin == "inventory" {
                    ensure!(
                        item.quantity == 1 && item.acquisition_minor == 0,
                        "owned items are single units with zero incremental cost"
                    );
                }
                total = total
                    .checked_add(item.acquisition_minor)
                    .ok_or_else(|| anyhow::anyhow!("BOM cost overflow"))?;
            }
            ensure!(total == b.candidate.acquisition.minor, "BOM total mismatch");
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workload {
    pub min_cores: u32,
    pub min_ram_gib: u32,
    pub min_storage_gib: u32,
    pub min_vram_gib: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub name: String,
    pub tagline: String,
    pub bind: String,
    pub allowed_hosts: Vec<String>,
    pub currency: String,
    pub candidate_limit: usize,
    pub search_limit: usize,
    pub workloads: BTreeMap<String, Workload>,
}
impl Config {
    pub fn load(path: &std::path::Path) -> Result<Self> {
        let v: Self = toml::from_str(&std::fs::read_to_string(path)?)?;
        ensure!(
            (1..=20).contains(&v.candidate_limit) && (1..=1_000_000).contains(&v.search_limit),
            "invalid search limits"
        );
        if v.workloads.is_empty() {
            bail!("configure at least one workload");
        }
        Money {
            minor: 0,
            currency: v.currency.clone(),
        }
        .validate()?;
        Ok(v)
    }
}
