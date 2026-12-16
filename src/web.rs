use crate::{exchange, model::*, planner, store::Store};
use anyhow::{Result, ensure};
use axum::{
    Router,
    extract::{DefaultBodyLimit, Form, State as AppState},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use std::{path::PathBuf, sync::Arc};
#[derive(Clone)]
pub struct WebState {
    pub db: PathBuf,
    pub config: Config,
    pub csrf: String,
}
pub fn router(state: WebState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/action", post(action))
        .route("/healthz", get(health))
        .route("/favicon.ico", get(|| async { StatusCode::NO_CONTENT }))
        .route(
            "/static/style.css",
            get(|| async {
                (
                    [(axum::http::header::CONTENT_TYPE, "text/css")],
                    include_str!("../static/style.css"),
                )
            }),
        )
        .route(
            "/static/htmx.min.js",
            get(|| async {
                (
                    [(axum::http::header::CONTENT_TYPE, "application/javascript")],
                    include_str!("../static/htmx.min.js"),
                )
            }),
        )
        .layer(axum::middleware::from_fn_with_state(
            Arc::new(state.clone()),
            local_boundary,
        ))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .with_state(Arc::new(state))
}
async fn local_boundary(
    AppState(s): AppState<Arc<WebState>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let allowed = request
        .headers()
        .get("host")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.parse::<axum::http::uri::Authority>().ok())
        .is_some_and(|a| {
            s.config
                .allowed_hosts
                .iter()
                .any(|host| host.eq_ignore_ascii_case(a.host()))
        });
    if !allowed {
        return (
            StatusCode::FORBIDDEN,
            "Host not allowed; configure allowed_hosts for a trusted endpoint",
        )
            .into_response();
    }
    let mut response = next.run(request).await;
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        (
            "content-security-policy",
            "default-src 'self'; script-src 'self'; style-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ),
    ] {
        response.headers_mut().insert(
            axum::http::HeaderName::from_static(name),
            axum::http::HeaderValue::from_static(value),
        );
    }
    response
}
pub async fn serve(db: PathBuf, config: Config, bind: &str) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(bind).await?;
    eprintln!("Scrapyard listening on http://{}", listener.local_addr()?);
    axum::serve(
        listener,
        router(WebState {
            db,
            config,
            csrf: id(),
        }),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    Ok(())
}
async fn shutdown() {
    #[cfg(unix)]
    {
        if let Ok(mut term) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
async fn health(AppState(s): AppState<Arc<WebState>>) -> Response {
    match tokio::task::spawn_blocking(move || Store::open(&s.db).and_then(|mut d| d.export())).await
    {
        Ok(Ok(_)) => (StatusCode::OK, "ok").into_response(),
        _ => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable").into_response(),
    }
}
async fn index(AppState(s): AppState<Arc<WebState>>) -> Response {
    match tokio::task::spawn_blocking(move || {
        let b = Store::open(&s.db)?.export()?;
        Ok::<_, anyhow::Error>(page(&s, &b, None, None))
    })
    .await
    {
        Ok(Ok(html)) => Html(html).into_response(),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "Cannot read database").into_response(),
    }
}
#[derive(Deserialize)]
struct Action {
    csrf: String,
    action: String,
    #[serde(default)]
    payload: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    price: String,
    #[serde(default)]
    shipping: String,
    #[serde(default)]
    component: String,
    #[serde(default)]
    advertised: String,
    #[serde(default)]
    location: String,
    #[serde(default)]
    verified: Option<String>,
    #[serde(default)]
    listing_id: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    budget: String,
    #[serde(default)]
    workload: String,
}
async fn action(
    AppState(s): AppState<Arc<WebState>>,
    headers: HeaderMap,
    Form(f): Form<Action>,
) -> Response {
    if f.csrf != s.csrf
        || headers
            .get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site")
    {
        return (StatusCode::FORBIDDEN, "Invalid form token or origin").into_response();
    }
    if let Some(origin) = headers.get("origin") {
        let valid = origin
            .to_str()
            .ok()
            .and_then(|s| url::Url::parse(s).ok())
            .zip(headers.get("host").and_then(|h| h.to_str().ok()))
            .is_some_and(|(url, host)| {
                url[url::Position::BeforeHost..url::Position::AfterPort] == *host
            });
        if !valid {
            return (StatusCode::FORBIDDEN, "Origin mismatch").into_response();
        }
    }
    let partial = headers.get("hx-request").is_some_and(|v| v == "true");
    match tokio::task::spawn_blocking(move || {
        let mut db = Store::open(&s.db)?;
        let mut plan = None;
        let result: Result<&str> = (|| match f.action.as_str() {
            "import" => {
                db.import(&exchange::decode(&f.payload, "json")?)?;
                Ok("Import recorded. Existing identical IDs were preserved.")
            }
            "listing" => {
                let parsed = url::Url::parse(&f.url)?;
                let money = |v: &str| -> Result<Option<Money>> {
                    if v.trim().is_empty() {
                        Ok(None)
                    } else {
                        Ok(Some(Money {
                            minor: parse_amount(v)?,
                            currency: s.config.currency.clone(),
                        }))
                    }
                };
                let l = Listing {
                    id: id(),
                    url: f.url,
                    source: parsed.host_str().unwrap_or("manual").into(),
                    component_id: (!f.component.is_empty()).then_some(f.component),
                    seller: None,
                    location: (!f.location.is_empty()).then_some(f.location),
                    advertised: f.advertised,
                    condition: None,
                    quantity: 1,
                    price_kind: PriceKind::Asking,
                    price: money(&f.price)?,
                    shipping: money(&f.shipping)?,
                    posted_at: None,
                    verified_at: f.verified.map(|_| now()),
                    missing: vec![],
                    state: State::Discovered,
                    duplicate_of: None,
                };
                db.import(&Bundle {
                    listings: vec![l],
                    ..Bundle::default()
                })?;
                Ok("Listing captured. No website was fetched.")
            }
            "transition" => {
                let state = serde_json::from_value(serde_json::Value::String(f.state))?;
                db.transition(&f.listing_id, state, f.note)?;
                Ok("Lifecycle event recorded.")
            }
            "offer" => {
                db.record_offer(
                    &f.listing_id,
                    Money {
                        minor: parse_amount(&f.price)?,
                        currency: s.config.currency.clone(),
                    },
                    (!f.note.is_empty()).then_some(f.note),
                )?;
                Ok("Offer recorded locally. No message was sent.")
            }
            "plan" => {
                let request = planner::Request {
                    budget: Money {
                        minor: parse_amount(&f.budget)?,
                        currency: s.config.currency.clone(),
                    },
                    workload: f.workload,
                    location: (!f.location.is_empty()).then_some(f.location),
                    min_ram_gib: None,
                    min_vram_gib: None,
                    max_power_w: None,
                };
                let result = planner::plan(&db.export()?, &s.config, &request)?;
                let builds = result
                    .candidates
                    .iter()
                    .map(|c| SavedBuild {
                        id: id(),
                        created_at: now(),
                        request: request.clone(),
                        candidate: c.clone(),
                    })
                    .collect();
                db.import(&Bundle {
                    builds,
                    ..Bundle::default()
                })?;
                plan = Some(result);
                Ok("Candidate builds saved. Verify every unresolved finding before acquisition.")
            }
            _ => anyhow::bail!("Unknown action"),
        })();
        let (status, message) = match result {
            Ok(m) => (StatusCode::OK, m.to_string()),
            Err(e) => (StatusCode::OK, format!("Action rejected: {e}")),
        };
        let b = db.export()?;
        let html = if partial {
            workspace(&s, &b, Some(&message), plan.as_ref())
        } else {
            page(&s, &b, Some(&message), plan.as_ref())
        };
        Ok::<_, anyhow::Error>((status, Html(html)))
    })
    .await
    {
        Ok(Ok(r)) => r.into_response(),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Database operation failed",
        )
            .into_response(),
    }
}
pub fn parse_amount(s: &str) -> Result<i64> {
    let s = s.trim();
    let parts: Vec<_> = s.split('.').collect();
    ensure!(
        !parts.is_empty()
            && parts.len() <= 2
            && !parts[0].is_empty()
            && parts[0].bytes().all(|b| b.is_ascii_digit()),
        "amount must be a nonnegative decimal with at most two fractional digits"
    );
    let whole: i64 = parts[0].parse()?;
    let fraction = parts.get(1).copied().unwrap_or("");
    ensure!(
        fraction.len() <= 2 && fraction.bytes().all(|b| b.is_ascii_digit()),
        "amount supports at most two fractional digits"
    );
    let frac = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<i64>()? * if fraction.len() == 1 { 10 } else { 1 }
    };
    let minor = whole
        .checked_mul(100)
        .and_then(|v| v.checked_add(frac))
        .ok_or_else(|| anyhow::anyhow!("amount overflow"))?;
    ensure!(minor <= 1_000_000_000_000, "amount exceeds supported range");
    Ok(minor)
}
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn price(m: Option<&Money>) -> String {
    m.map(|v| format!("{} {}.{:02}", v.currency, v.minor / 100, v.minor % 100))
        .unwrap_or("unknown".into())
}
fn form(s: &WebState, action: &str) -> String {
    format!(
        r##"<form method="post" action="/action" hx-post="/action" hx-target="#workspace" hx-swap="outerHTML"><input type="hidden" name="csrf" value="{}"><input type="hidden" name="action" value="{}">"##,
        escape(&s.csrf),
        action
    )
}
fn page(s: &WebState, b: &Bundle, message: Option<&str>, plan: Option<&planner::Plan>) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="htmx-config" content='{{"allowEval":false,"includeIndicatorStyles":false}}'><title>{} / Reclaimed compute</title><link rel="stylesheet" href="/static/style.css"><script src="/static/htmx.min.js" defer></script></head><body><header><a class="wordmark" href="/">SCRAP<span>YARD</span><i>↗</i></a><div class="project">MOIST INFRASTRUCTURE<br><span>FIELD WORKBENCH / 01</span></div></header>{}<footer>USEFUL CAPABILITY, NOT NOVELTY. <span>LOCAL-FIRST · HUMAN-APPROVED ACQUISITION</span></footer></body></html>"#,
        escape(&s.config.name),
        workspace(s, b, message, plan)
    )
}
fn workspace(
    s: &WebState,
    b: &Bundle,
    message: Option<&str>,
    plan: Option<&planner::Plan>,
) -> String {
    let mut h = format!(
        r##"<main id="workspace"><section class="intro"><div><p class="eyebrow">RECLAIM / REBUILD / REDEPLOY</p><h1>{}</h1><p class="lede">Put overlooked hardware back to work.<br>Start with what you own. Acquire only what you need.</p></div><svg class="board" viewBox="0 0 300 170" role="img" aria-label="Technical motherboard diagram"><g fill="none" stroke="currentColor"><rect x="20" y="10" width="260" height="150" rx="3"/><rect x="65" y="38" width="80" height="80"/><rect x="78" y="51" width="54" height="54"/><path d="M145 52h35v-25h40M145 70h45v-35h40M145 90h35v40h70M105 118v22h145M65 65H35v60"/><path stroke-width="7" d="M210 45v65m20-65v65m-170 25h90"/><circle cx="30" cy="20" r="3"/><circle cx="270" cy="150" r="3"/></g><text x="86" y="83" fill="currentColor" font-size="10">RE:USE</text></svg></section><nav><a href="#yard">01 / PROSPECTS <b>{:02}</b></a><a href="#inventory">02 / OWNED <b>{:02}</b></a><a href="#plan">03 / BUILD PLANNER</a><a href="#ledger">04 / FIELD LOG</a></nav>"##,
        escape(&s.config.tagline),
        b.listings.len(),
        b.inventory.len()
    );
    if let Some(m) = message {
        h.push_str(&format!("<p class=notice role=status>{}</p>", escape(m)));
    }
    h.push_str("<section id=yard><div class=section-head><h2>Acquisition yard</h2><span>ASKING ≠ SOLD · SHIPPING SHOWN SEPARATELY</span></div><div class=table-wrap><table><thead><tr><th>Hardware / source</th><th>Location</th><th>Price / kind</th><th>Shipping</th><th>State</th><th>Evidence</th></tr></thead><tbody>");
    for l in &b.listings {
        let name = l
            .component_id
            .as_ref()
            .and_then(|id| b.components.iter().find(|c| c.id == *id))
            .map(|c| c.model.as_str())
            .unwrap_or("Unidentified hardware");
        h.push_str(&format!("<tr><td><a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a><small>{} · {} unit(s)</small><small>{}</small></td><td>{}</td><td class=number>{}<small>{:?}</small></td><td class=number>{}</td><td><span class=badge>{:?}</span></td><td>{}<small>{}</small></td></tr>",escape(&l.url),escape(name),escape(&l.source),l.quantity,escape(&l.id),escape(l.location.as_deref().unwrap_or("unknown")),price(l.price.as_ref()),l.price_kind,price(l.shipping.as_ref()),l.state,if l.verified_at.is_some(){"Availability recorded"}else{"Unverified"},escape(&l.advertised)));
    }
    if b.listings.is_empty() {
        h.push_str("<tr><td colspan=6>No prospects yet. Capture a listing below or import a bundle.</td></tr>");
    }
    h.push_str("</tbody></table></div><details><summary>+ Capture a listing</summary>");
    h.push_str(&form(s, "listing"));
    h.push_str("<div class=form-grid><label>Listing URL<input name=url type=url required placeholder=\"https://…\"></label><label>Catalog component<select name=component><option value=\"\">Unidentified — verify later</option>");
    for c in &b.components {
        h.push_str(&format!(
            "<option value=\"{}\">{}</option>",
            escape(&c.id),
            escape(&c.model)
        ));
    }
    h.push_str("</select></label><label>Asking price<input name=price inputmode=decimal placeholder=\"Unknown\"></label><label>Shipping<input name=shipping inputmode=decimal placeholder=\"Unknown; enter 0 for pickup\"></label><label>Location<input name=location placeholder=\"City or pickup area\"></label><label class=check><input name=verified type=checkbox value=yes>I checked availability</label><label class=wide>Exact advertised specifications<textarea name=advertised rows=3></textarea></label></div><button>Capture prospect ↗</button></form></details></section>");
    h.push_str("<section id=inventory><div class=section-head><h2>Already in your hands</h2><span>OWNED HARDWARE / REUSE FIRST</span></div><div class=table-wrap><table><thead><tr><th>Component</th><th>Kind</th><th>Location</th><th>State / system</th><th>Acquisition</th></tr></thead><tbody>");
    for i in &b.inventory {
        let c = b.components.iter().find(|c| c.id == i.component_id);
        h.push_str(&format!("<tr><td>{}<small>{}</small></td><td>{}</td><td>{}</td><td>{:?}<small>{}</small></td><td>{}</td></tr>",escape(c.map(|c|c.model.as_str()).unwrap_or("Unknown")),escape(&i.id),c.map(|c|format!("{:?}", c.kind)).unwrap_or_else(||"Unknown".into()),escape(&i.location),i.state,escape(i.system.as_deref().unwrap_or("Spare / uninstalled")),price(i.cost.as_ref())));
    }
    if b.inventory.is_empty() {
        h.push_str(
            "<tr><td colspan=5>Catalog your spare parts with the bundle importer below.</td></tr>",
        );
    }
    h.push_str("</tbody></table></div><details><summary>+ Import catalog, inventory or listing records</summary><p>Paste a schema v1 JSON bundle. Imports are atomic; identical records are idempotent. See data/demo.json for a complete example. Use the CLI for YAML/CSV and explicit edits.</p>");
    h.push_str(&form(s, "import"));
    h.push_str("<label>Bundle JSON<textarea name=payload rows=9 required spellcheck=false placeholder='{\"schema_version\":1,\"components\":[],\"inventory\":[]}'></textarea></label><button>Import records ↗</button></form></details></section>");
    h.push_str("<section id=plan><div class=section-head><h2>What can we put to work?</h2><span>DETERMINISTIC / WORKLOAD-AWARE</span></div>");
    h.push_str(&form(s, "plan"));
    h.push_str("<div class=plan-controls><label>Acquisition budget<input name=budget required inputmode=decimal value=400></label><label>Workload<select name=workload>");
    for k in s.config.workloads.keys() {
        h.push_str(&format!("<option>{}</option>", escape(k)));
    }
    h.push_str("</select></label><label>Location contains<input name=location placeholder=\"Any recorded location\"></label><button>Find a practical build ↗</button></div></form>");
    if let Some(plan) = plan {
        h.push_str(&format!(
            "<p class=muted>{} combinations examined. Search truncated: {}. {}</p>",
            plan.searched,
            plan.truncated,
            escape(&plan.scope)
        ));
        for (n, c) in plan.candidates.iter().enumerate() {
            let capacity = |value: Option<u64>, unit: &str| {
                value.map_or_else(|| "unknown".to_owned(), |n| format!("{n}{unit}"))
            };
            h.push_str(&format!("<article class=candidate><div class=section-head><h3>Route {:02} <span class=badge>{:?}</span></h3><strong>{}</strong></div><p>Cores {} · RAM {} · VRAM {} · Storage {}</p><p>Capacity requirements met: {}. Missing core categories: {:?}.</p><ul>",n+1,c.status,price(Some(&c.acquisition)),capacity(c.cores,""),capacity(c.ram_gib," GiB"),capacity(c.vram_gib," GiB"),capacity(c.storage_gib," GiB"),c.requirements_met,c.missing));
            for item in &c.bom {
                let name = b
                    .components
                    .iter()
                    .find(|p| p.id == item.component_id)
                    .map(|c| c.model.as_str())
                    .unwrap_or(&item.component_id);
                h.push_str(&format!(
                    "<li>{} × {} <small>{} / {}</small></li>",
                    item.quantity,
                    escape(name),
                    escape(&item.origin),
                    escape(&item.source_id)
                ));
            }
            h.push_str("</ul><details><summary>Compatibility findings & assembly order</summary>");
            for f in &c.findings {
                h.push_str(&format!(
                    "<p><span class=badge>{:?}</span> <b>{}</b> — {}</p>",
                    f.status,
                    escape(&f.rule),
                    escape(&f.explanation)
                ));
            }
            h.push_str("<ol>");
            for step in &c.assembly_order {
                h.push_str(&format!("<li>{}</li>", escape(step)));
            }
            h.push_str("</ol></details></article>");
        }
        if plan.candidates.is_empty() {
            h.push_str("<p class=notice>No feasible candidate. Add catalogued parts or adjust budget and requirements.</p>");
        }
        h.push_str("<details><summary>Excluded prospects</summary><ul>");
        for e in &plan.exclusions {
            h.push_str(&format!("<li>{}</li>", escape(e)));
        }
        h.push_str("</ul></details>");
    } else {
        h.push_str("<div class=empty-plan><span>CPU → BOARD → MEMORY → STORAGE → POWER → CHASSIS → COOLING</span><p>Your inventory and local prospects become a bill of materials.<br>Unknown specifications stay unknown. Compatibility checks show what to verify.</p></div>");
    }
    h.push_str("</section>");
    h.push_str("<section id=ledger><div class=section-head><h2>Procurement field log</h2><span>RECORD HERE. CONTACT SELLERS YOURSELF.</span></div><div class=two-col><div>");
    h.push_str(&form(s, "transition"));
    h.push_str("<h3>Move a prospect</h3><label>Listing<select name=listing_id required>");
    for l in &b.listings {
        h.push_str(&format!(
            "<option value=\"{}\">{} · {:?}</option>",
            escape(&l.id),
            escape(&l.id),
            l.state
        ));
    }
    h.push_str("</select></label><label>Next state<select name=state>");
    for state in [
        "watching",
        "contacted",
        "negotiating",
        "offer_accepted",
        "pickup_scheduled",
        "acquired",
        "testing",
        "available",
        "installed",
        "retired",
        "resold",
        "recycled",
        "unavailable",
        "discovered",
    ] {
        h.push_str(&format!("<option>{state}</option>"));
    }
    h.push_str("</select></label><label>Notes<input name=note></label><button>Record transition</button></form></div><div>");
    h.push_str(&form(s, "offer"));
    h.push_str("<h3>Record an offer</h3><label>Listing<select name=listing_id required>");
    for l in &b.listings {
        h.push_str(&format!("<option>{}</option>", escape(&l.id)));
    }
    h.push_str("</select></label><label>Offer amount<input name=price inputmode=decimal required></label><label>Seller response / notes<input name=note></label><button>Record offer</button></form></div></div><details><summary>History and saved build records</summary><pre>");
    h.push_str(&escape(&serde_json::to_string_pretty(&serde_json::json!({"events":b.events,"offers":b.offers,"builds":b.builds.iter().map(|x|serde_json::json!({"id":x.id,"created_at":x.created_at,"cost":x.candidate.acquisition})).collect::<Vec<_>>()})).unwrap_or_default()));
    h.push_str("</pre></details></section></main>");
    h
}
