use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use scrapyard::{compatibility, exchange, integrations, model::*, planner, store::Store, web};
use std::{io::Write, path::PathBuf};
#[derive(Parser)]
#[command(
    version,
    about = "Yesterday's New Compute. A Moist Infrastructure project."
)]
struct Cli {
    #[arg(
        long,
        env = "SCRAPYARD_DB",
        default_value = "scrapyard.sqlite3",
        global = true
    )]
    db: PathBuf,
    #[arg(
        long,
        env = "SCRAPYARD_CONFIG",
        default_value = "config/scrapyard.toml",
        global = true
    )]
    config: PathBuf,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Initialize the database and apply migrations.
    Init,
    /// Import a versioned JSON, YAML or lossless CSV bundle atomically.
    Import {
        file: PathBuf,
        #[arg(long)]
        format: Option<String>,
    },
    /// Export a consistent backup to stdout or a new file (never overwrites).
    Export {
        #[arg(long, default_value = "json")]
        format: String,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    Catalog {
        #[command(subcommand)]
        command: Catalog,
    },
    Listing {
        #[command(subcommand)]
        command: ListingCmd,
    },
    Prospects {
        #[command(subcommand)]
        command: Prospects,
    },
    Offer {
        #[command(subcommand)]
        command: Offers,
    },
    Inventory {
        #[command(subcommand)]
        command: InventoryCmd,
    },
    Build {
        #[command(subcommand)]
        command: BuildCmd,
    },
    /// Search recorded local listings. Does not query marketplaces.
    Discover { query: String },
    Prices {
        #[command(subcommand)]
        command: Prices,
    },
    Report {
        #[command(subcommand)]
        command: Report,
    },
    /// Serve the local HTMX workbench.
    Serve {
        #[arg(long)]
        bind: Option<String>,
    },
    /// Run read-only MCP over stdio.
    Mcp,
}
#[derive(Subcommand)]
enum Catalog {
    List,
    Add { file: PathBuf },
    Edit { file: PathBuf },
}
#[derive(Subcommand)]
enum ListingCmd {
    Add {
        url: String,
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        component: Option<String>,
        #[arg(long, default_value = "")]
        advertised: String,
        #[arg(long)]
        price: Option<String>,
        #[arg(long)]
        shipping: Option<String>,
        #[arg(long)]
        location: Option<String>,
        #[arg(long)]
        verified: bool,
    },
    Edit {
        file: PathBuf,
    },
    Show {
        id: String,
    },
    Duplicates,
}
#[derive(Subcommand)]
enum Prospects {
    List,
    Transition {
        id: String,
        state: String,
        #[arg(long, default_value = "")]
        note: String,
    },
}
#[derive(Subcommand)]
enum Offers {
    Record {
        listing_id: String,
        amount: String,
        #[arg(long)]
        response: Option<String>,
    },
}
#[derive(Subcommand)]
enum InventoryCmd {
    List,
    Add {
        file: PathBuf,
    },
    Edit {
        file: PathBuf,
    },
    /// Capture lscpu/lsblk evidence into an importable bundle; no sudo and no automatic import.
    Scan {
        #[arg(long, default_value = "lscpu")]
        tool: String,
        #[arg(long)]
        file: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum BuildCmd {
    Plan {
        #[arg(long)]
        budget: String,
        #[arg(long, default_value = "development")]
        workload: String,
        #[arg(long)]
        location: Option<String>,
        #[arg(long)]
        min_ram_gib: Option<u32>,
        #[arg(long)]
        min_vram_gib: Option<u32>,
        #[arg(long)]
        max_power_w: Option<u32>,
        #[arg(long)]
        save: bool,
    },
    Validate {
        build_id: String,
    },
    Check {
        component_ids: Vec<String>,
    },
    List,
}
#[derive(Subcommand)]
enum Prices {
    History { component_id: String },
}
#[derive(Subcommand)]
enum Report {
    Economics,
}
fn output(v: impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&v)?);
    Ok(())
}
fn file<T: serde::de::DeserializeOwned>(p: PathBuf) -> Result<T> {
    Ok(serde_json::from_str(&std::fs::read_to_string(p)?)?)
}
fn money(s: &str, cfg: &Config) -> Result<Money> {
    Ok(Money {
        minor: web::parse_amount(s)?,
        currency: cfg.currency.clone(),
    })
}
fn state(s: &str) -> Result<State> {
    Ok(serde_json::from_value(serde_json::Value::String(s.into()))?)
}
#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("scrapyard: {e:#}");
        std::process::exit(2);
    }
}
async fn run() -> Result<()> {
    let cli = Cli::parse();
    let cfg = Config::load(&cli.config).with_context(|| {
        format!(
            "loading {} (set --config or SCRAPYARD_CONFIG)",
            cli.config.display()
        )
    })?;
    let mut db = Store::open(&cli.db)?;
    match cli.command {
        Command::Init => output(serde_json::json!({"database":cli.db,"schema_version":1})),
        Command::Import { file, format } => {
            let format = format.unwrap_or_else(|| {
                file.extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("json")
                    .into()
            });
            let b = exchange::decode(&std::fs::read_to_string(file)?, &format)?;
            db.import(&b)?;
            output(serde_json::json!({"imported":true}))
        }
        Command::Export {
            format,
            output: dest,
        } => {
            let data = exchange::encode(&db.export()?, &format)?;
            if let Some(path) = dest {
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)?;
                f.write_all(data.as_bytes())?;
                f.sync_all()?;
            } else {
                println!("{data}");
            }
            Ok(())
        }
        Command::Catalog { command } => match command {
            Catalog::List => output(db.export()?.components),
            Catalog::Add { file: p } => {
                let c: Component = file(p)?;
                db.import(&Bundle {
                    components: vec![c],
                    ..Bundle::default()
                })
            }
            Catalog::Edit { file: p } => db.revise_component(file(p)?),
        },
        Command::Listing { command } => match command {
            ListingCmd::Add {
                url,
                source,
                id,
                component,
                advertised,
                price,
                shipping,
                location,
                verified,
            } => {
                let source = source.unwrap_or(
                    url::Url::parse(&url)?
                        .host_str()
                        .context("URL needs a host")?
                        .into(),
                );
                let l = Listing {
                    id: id.unwrap_or_else(scrapyard::model::id),
                    url,
                    source,
                    component_id: component,
                    seller: None,
                    location,
                    advertised,
                    condition: None,
                    quantity: 1,
                    price_kind: PriceKind::Asking,
                    price: price.as_deref().map(|s| money(s, &cfg)).transpose()?,
                    shipping: shipping.as_deref().map(|s| money(s, &cfg)).transpose()?,
                    posted_at: None,
                    verified_at: verified.then(now),
                    missing: vec![],
                    state: State::Discovered,
                    duplicate_of: None,
                };
                db.import(&Bundle {
                    listings: vec![l.clone()],
                    ..Bundle::default()
                })?;
                output(l)
            }
            ListingCmd::Edit { file: p } => db.revise_listing(file(p)?),
            ListingCmd::Show { id } => output(db.listing(&id)?),
            ListingCmd::Duplicates => output(integrations::duplicate_candidates(&db.export()?)),
        },
        Command::Prospects { command } => match command {
            Prospects::List => output(db.export()?.listings),
            Prospects::Transition { id, state: s, note } => db.transition(&id, state(&s)?, note),
        },
        Command::Offer {
            command:
                Offers::Record {
                    listing_id,
                    amount,
                    response,
                },
        } => output(db.record_offer(&listing_id, money(&amount, &cfg)?, response)?),
        Command::Inventory { command } => match command {
            InventoryCmd::List => output(db.export()?.inventory),
            InventoryCmd::Add { file: p } => db.import(&Bundle {
                inventory: vec![file(p)?],
                ..Bundle::default()
            }),
            InventoryCmd::Edit { file: p } => db.revise_inventory(file(p)?),
            InventoryCmd::Scan { tool, file } => output(scan(&tool, file)?),
        },
        Command::Build { command } => match command {
            BuildCmd::Plan {
                budget,
                workload,
                location,
                min_ram_gib,
                min_vram_gib,
                max_power_w,
                save,
            } => {
                let r = planner::Request {
                    budget: money(&budget, &cfg)?,
                    workload,
                    location,
                    min_ram_gib,
                    min_vram_gib,
                    max_power_w,
                };
                let plan = planner::plan(&db.export()?, &cfg, &r)?;
                if save {
                    let builds = plan
                        .candidates
                        .iter()
                        .map(|c| SavedBuild {
                            id: id(),
                            created_at: now(),
                            request: r.clone(),
                            candidate: c.clone(),
                        })
                        .collect();
                    db.import(&Bundle {
                        builds,
                        ..Bundle::default()
                    })?;
                }
                output(plan)
            }
            BuildCmd::Validate { build_id } => {
                let b = db.export()?;
                let saved = b
                    .builds
                    .iter()
                    .find(|s| s.id == build_id)
                    .context("build not found")?;
                let mut parts = vec![];
                for item in &saved.candidate.bom {
                    let c = b
                        .components
                        .iter()
                        .find(|c| c.id == item.component_id)
                        .context("catalog component missing")?;
                    ensure!(item.quantity <= 256, "invalid BOM quantity");
                    for _ in 0..item.quantity {
                        parts.push(c);
                    }
                }
                output(compatibility::validate(&parts))
            }
            BuildCmd::Check { component_ids } => {
                ensure!(component_ids.len() <= 256, "at most 256 components");
                let b = db.export()?;
                let parts: Result<Vec<_>> = component_ids
                    .iter()
                    .map(|id| {
                        b.components
                            .iter()
                            .find(|c| c.id == *id)
                            .context("unknown component")
                    })
                    .collect();
                output(compatibility::validate(&parts?))
            }
            BuildCmd::List => output(db.export()?.builds),
        },
        Command::Discover { query } => {
            let b = db.export()?;
            let q = query.to_lowercase();
            output(
                b.listings
                    .iter()
                    .filter(|l| {
                        l.advertised.to_lowercase().contains(&q)
                            || l.url.to_lowercase().contains(&q)
                    })
                    .collect::<Vec<_>>(),
            )
        }
        Command::Prices {
            command: Prices::History { component_id },
        } => {
            let b = db.export()?;
            output(
                b.snapshots
                    .iter()
                    .filter(|s| s.listing.component_id.as_deref() == Some(&component_id))
                    .collect::<Vec<_>>(),
            )
        }
        Command::Report {
            command: Report::Economics,
        } => output(economics(&db.export()?)),
        Command::Serve { bind } => {
            let bind = bind.unwrap_or(cfg.bind.clone());
            drop(db);
            web::serve(cli.db, cfg, &bind).await
        }
        Command::Mcp => integrations::mcp(
            std::io::stdin().lock(),
            std::io::stdout().lock(),
            &mut db,
            &cfg,
        ),
    }
}
fn economics(b: &Bundle) -> serde_json::Value {
    serde_json::json!(b.listings.iter().map(|l|{
        let c=b.components.iter().find(|c|Some(&c.id)==l.component_id.as_ref());
        let total=l.price.as_ref().zip(l.shipping.as_ref()).map(|(p,s)|p.minor+s.minor);
        let per=|n:Option<u32>|total.zip(n).filter(|(_,n)|*n>0).map(|(v,n)|v as f64 / f64::from(n));
        serde_json::json!({"listing_id":l.id,"price_kind":l.price_kind,"currency":l.price.as_ref().map(|p|&p.currency),"acquisition_minor_per_unit":total,"cost_minor_per_core":per(c.and_then(|c|c.specs.cores)),"cost_minor_per_ram_gib":per(c.filter(|c|c.kind==Kind::Memory).and_then(|c|c.specs.capacity_gib)),"cost_minor_per_vram_gib":per(c.and_then(|c|c.specs.vram_gib)),"quality":"estimated","annual_electricity_cost":null,"note":"Entered per-unit price plus shipping; bids are not final acquisition prices. Electricity needs measured draw, duty cycle and tariff."})
    }).collect::<Vec<_>>())
}
fn scan(tool: &str, path: Option<PathBuf>) -> Result<Bundle> {
    ensure!(
        matches!(tool, "lscpu" | "lsblk"),
        "MVP imports lscpu and lsblk only; other tools remain roadmap work"
    );
    let raw = if let Some(path) = path {
        std::fs::read_to_string(path)?
    } else {
        let args = if tool == "lscpu" {
            vec!["--json"]
        } else {
            vec![
                "--json",
                "--bytes",
                "--output",
                "NAME,MODEL,SERIAL,SIZE,TYPE",
            ]
        };
        let result = std::process::Command::new(tool)
            .args(args)
            .env("LC_ALL", "C")
            .output()?;
        ensure!(result.status.success(), "hardware tool failed");
        String::from_utf8(result.stdout)?
    };
    let data: serde_json::Value = serde_json::from_str(&raw)?;
    let mut b = Bundle::default();
    let evidence = Evidence {
        source: tool.into(),
        observed_at: now(),
        quality: Quality::Measured,
        note: raw.clone(),
    };
    if tool == "lscpu" {
        let rows = data["lscpu"].as_array().context("lscpu array missing")?;
        let value = |name: &str| {
            rows.iter()
                .find(|v| v["field"] == name)
                .and_then(|v| v["data"].as_str())
                .map(String::from)
        };
        let model = value("Model name:").context("CPU model not reported")?;
        b.components.push(Component{id:id(),kind:Kind::Cpu,manufacturer:value("Vendor ID:").unwrap_or_default(),model,part_number:None,release_date:None,aliases:vec![],specs:Specs{architecture:value("Architecture:"),..Specs::default()},evidence:vec![evidence],notes:"Review before import. Host logical CPU counts do not establish physical CPU core count or socket compatibility.".into()});
    } else {
        for disk in data["blockdevices"]
            .as_array()
            .context("blockdevices missing")?
            .iter()
            .filter(|d| d["type"] == "disk")
        {
            let size = disk["size"]
                .as_u64()
                .or_else(|| disk["size"].as_str().and_then(|s| s.parse().ok()));
            b.components.push(Component{id:id(),kind:Kind::Storage,manufacturer:String::new(),model:disk["model"].as_str().unwrap_or("Unidentified disk").trim().into(),part_number:None,release_date:None,aliases:vec![],specs:Specs{capacity_gib:size.and_then(|s|u32::try_from(s/(1024*1024*1024)).ok()),..Specs::default()},evidence:vec![evidence.clone()],notes:format!("Device {}. Review model identity; interface remains unknown. Capacity is whole GiB rounded down.",disk["name"])});
        }
    }
    b.validate()?;
    Ok(b)
}
