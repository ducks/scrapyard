use anyhow::{Result, ensure};
use std::{collections::HashMap, path::PathBuf};
#[derive(clap::Parser)]
#[command(version)]
pub struct Options {
    #[arg(
        long,
        default_value = "config/scrapyard.toml",
        env = "SCRAPYARD_CONFIG"
    )]
    pub config: PathBuf,
    #[arg(long, env = "SCRAPYARD_DB")]
    pub db: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Command,
}
#[derive(clap::Subcommand)]
pub enum Command {
    Serve {
        #[arg(long, env = "SCRAPYARD_BIND")]
        bind: Option<String>,
        #[arg(long, env = "SCRAPYARD_ORIGIN")]
        origin: Option<String>,
    },
    Check,
    /// Create the first administrator with a password read from standard input.
    Bootstrap {
        #[arg(long)]
        user: String,
    },
    /// Grant administrative privileges to an existing account.
    Promote {
        #[arg(long)]
        user: String,
    },
    /// Render a standalone catalogue of one account’s shared builds.
    Export {
        #[arg(long)]
        user: String,
        #[arg(long)]
        output: PathBuf,
    },
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub name: String,
    pub organization: String,
    pub organization_url: Option<String>,
    pub catalogue_url: Option<String>,
    pub catalogue_image: Option<PathBuf>,
    pub tagline: String,
    pub footer: String,
    pub database: PathBuf,
    pub bind: String,
    pub origin: String,
    pub currency: String,
    pub registration: bool,
    #[serde(default)]
    pub limits: crate::guard::Limits,
    #[serde(default)]
    pub invite_only: bool,
    #[serde(default)]
    pub quotas: crate::admin::Quotas,
    pub sendmail: Option<PathBuf>,
    pub session_hours: u32,
    pub categories: Vec<String>,
    pub display_font: Option<PathBuf>,
}
impl Config {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=86400).contains(&self.limits.window_seconds)
                && self.limits.posts_per_ip > 0
                && self.limits.auth_per_ip > 0
                && self.limits.auth_per_identity > 0,
            "Invalid request limits"
        );
        ensure!(
            !self.name.chars().any(char::is_control),
            "Invalid mail header"
        );
        if self.limits.trust_loopback_proxy {
            ensure!(
                self.bind
                    .parse::<std::net::SocketAddr>()?
                    .ip()
                    .is_loopback(),
                "Trusted proxy requires a loopback listener"
            );
        }
        if let Some(base) = &self.catalogue_url {
            let u = url::Url::parse(base)?;
            ensure!(
                u.scheme() == "https"
                    && u.host().is_some()
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.query().is_none()
                    && u.fragment().is_none()
                    && base.ends_with('/'),
                "Use an HTTPS catalogue URL ending in / without credentials, query or fragment"
            );
        }
        if let Some(link) = &self.organization_url {
            ensure!(
                url::Url::parse(link)?.scheme() == "https",
                "Use HTTPS for the organization link"
            );
        }
        let url = url::Url::parse(&self.origin)?;
        ensure!(
            url.origin().ascii_serialization() == self.origin
                && (url.scheme() == "https"
                    || (url.scheme() == "http"
                        && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))),
            "Use canonical HTTPS or local HTTP origin"
        );
        ensure!(
            self.currency.len() == 3
                && self.currency.bytes().all(|b| b.is_ascii_uppercase())
                && (1..=8760).contains(&self.session_hours)
                && !self.categories.is_empty(),
            "Invalid settings"
        );
        Ok(())
    }
}
pub fn id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
pub type Form = HashMap<String, String>;
pub fn value<'a>(f: &'a Form, k: &str) -> &'a str {
    f.get(k).map_or("", |s| s.trim())
}
#[derive(Debug)]
pub struct Problem(pub &'static str);
impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Problem {}
pub fn require(ok: bool, msg: &'static str) -> Result<()> {
    if !ok {
        return Err(Problem(msg).into());
    }
    Ok(())
}
pub fn price(s: &str) -> Result<Option<i64>> {
    if s.is_empty() {
        return Ok(None);
    }
    let (a, b) = s.split_once('.').unwrap_or((s, ""));
    require(
        !a.is_empty()
            && a.len() <= 9
            && b.len() <= 2
            && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()),
        "Enter a nonnegative amount with up to two decimal places.",
    )?;
    Ok(Some(
        a.parse::<i64>()? * 100 + format!("{b:0<2}").parse::<i64>()?,
    ))
}
pub fn amount(n: Option<i64>) -> String {
    n.map_or_else(String::new, |v| format!("{}.{:02}", v / 100, v % 100))
}
pub const STAGES: [&str; 4] = ["Planning", "Assembling", "Testing", "In service"];
#[derive(Default, serde::Serialize)]
pub struct Build {
    pub id: String,
    pub name: String,
    pub description: String,
    pub stage: String,
    #[serde(skip)]
    pub share: String,
    pub slug: String,
    pub count: i64,
}
#[derive(Default, serde::Serialize)]
pub struct Item {
    pub id: String,
    pub model: String,
    pub category: String,
    pub note: String,
    pub cost: String,
    pub build: String,
    pub machine: String,
    pub acquisition: String,
    pub bundle: String,
}
#[derive(Default, serde::Serialize)]
pub struct Purchase {
    pub id: String,
    pub name: String,
    pub cost: String,
    pub note: String,
    pub count: i64,
}
#[derive(Default, serde::Serialize)]
pub struct Workspace {
    pub builds: Vec<Build>,
    pub items: Vec<Item>,
    pub bundles: Vec<Purchase>,
}

impl Workspace {
    pub fn has_spares(&self) -> bool {
        self.items.iter().any(|item| item.build.is_empty())
    }
}
