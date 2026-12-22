use crate::{
    auth,
    model::*,
    store::{self, PublicBuild},
};
use anyhow::Result;
use askama::Template;
use axum::{
    Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode, Uri, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use std::sync::Arc;
type App = Arc<Config>;
#[derive(Template)]
#[template(path = "page.html")]
struct Page<'a> {
    cfg: &'a Config,
    tab: &'a str,
    username: String,
    csrf: String,
    data: Workspace,
    build: Build,
    public: PublicBuild,
    blank: Item,
    purchase: Purchase,
    stages: &'a [&'a str],
    subtotal: String,
    priced: usize,
    connected: bool,
    admin: bool,
    panel: crate::admin::Panel,
    slug: String,
    account: crate::account::Settings,
    notice: bool,
    discoverable: bool,
    search: crate::community::Search,
    cards: Vec<crate::community::Card>,
    handle: String,
}
pub fn app(cfg: Config) -> Result<Router> {
    let font = cfg
        .display_font
        .as_ref()
        .map(std::fs::read)
        .transpose()?
        .map(axum::body::Bytes::from);
    let authority = cfg.origin.split_once("://").unwrap().1.to_owned();
    let canonical = cfg.origin.clone();
    let alias = canonical
        .strip_prefix("http://127.0.0.1")
        .map(|port| format!("localhost{port}"));
    Ok(Router::new().route("/healthz",get(crate::guard::health)).route("/admin",get(view)).route("/settings",get(view)).route("/recover",get(view)).route("/dashboard",get(view)).route("/explore",get(view)).route("/{handle}",get(view)).route("/{handle}/{slug}",get(view)).route("/mcp",post(crate::guard::mcp)).route("/connections",get(view)).route("/",get(view)).route("/register",get(view)).route("/builds",get(view)).route("/builds/{id}",get(view)).route("/inventory",get(view)).route("/acquisitions",get(view)).route("/share/{id}",get(view)).route("/action",post(change))
.route("/static/{file}",get(asset)).route("/favicon.ico",get(||async{asset(Path("mark.svg".into())).await}))
.route("/static/display.woff2",get(move||async move{match font{Some(bytes)=>([(header::CONTENT_TYPE,"font/woff2")],bytes).into_response(),None=>StatusCode::NOT_FOUND.into_response()}}))
.layer(DefaultBodyLimit::max(65536))
.layer(axum::middleware::from_fn(move|req:axum::extract::Request,next:axum::middleware::Next|{
let valid=req.headers().get("host").is_some_and(|h|h==authority.as_str());
let redirect = if matches!(*req.method(), axum::http::Method::GET | axum::http::Method::HEAD)
    && alias.as_ref().is_some_and(|a| req.headers().get("host").is_some_and(|h| h==a.as_str())) {
    let path = req.uri().path_and_query().map_or("/", |v| v.as_str());
    Some(Redirect::to(&format!("{canonical}{path}")))
} else { None };
async move{
if let Some(r)=redirect{return r.into_response()}
if !valid{return StatusCode::BAD_REQUEST.into_response()}
let index=req.uri().path().starts_with("/@") || matches!(req.uri().path(),"/"|"/explore");
let started=std::time::Instant::now();
let mut res=next.run(req).await;
if res.status().is_server_error()||res.status()==StatusCode::TOO_MANY_REQUESTS||started.elapsed().as_secs()>=2{
    eprintln!("request status={} elapsed_ms={}",res.status().as_u16(),started.elapsed().as_millis());
}
if !index || !res.status().is_success(){res.headers_mut().insert("x-robots-tag",header::HeaderValue::from_static("noindex"));}
for (key,val) in [("content-security-policy","default-src 'self'; script-src 'none'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"),("cache-control","no-store"),("x-content-type-options","nosniff"),("referrer-policy","same-origin")]{res.headers_mut().insert(key,header::HeaderValue::from_static(val));}res}
})).with_state(Arc::new(cfg)))
}
async fn asset(Path(file): Path<String>) -> Response {
    let (mime, data): (&str, &[u8]) = match file.as_str() {
        "style.css" => ("text/css", include_bytes!("../static/style.css")),
        "rack.svg" => ("image/svg+xml", include_bytes!("../static/rack.svg")),
        "mark.svg" => ("image/svg+xml", include_bytes!("../static/mark.svg")),
        "plex.woff2" => (
            "font/woff2",
            include_bytes!("../static/fonts/ibm-plex-mono-latin-400.woff2"),
        ),
        "plex-semibold.woff2" => (
            "font/woff2",
            include_bytes!("../static/fonts/ibm-plex-mono-latin-600.woff2"),
        ),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, mime)], data).into_response()
}
async fn run(job: impl FnOnce() -> Result<Response> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(job).await{
Ok(Ok(r))=>r,
Ok(Err(e)) if e.is::<Problem>()=>(StatusCode::UNPROCESSABLE_ENTITY,Html(format!("<link rel=stylesheet href=/static/style.css><section><h2>Check entry</h2><p>{}</p>Use Back to edit your entry or <a href=/>return home</a>.</section>",e.downcast_ref::<Problem>().unwrap().0))).into_response(),
_=>{eprintln!("Request failed");StatusCode::INTERNAL_SERVER_ERROR.into_response()}}
}
fn cookie<'a>(headers: &'a HeaderMap, key: &str) -> &'a str {
    headers
        .get("cookie")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("")
        .split(';')
        .filter_map(|s| s.trim().split_once('='))
        .find(|(k, v)| *k == key && v.len() == 32 && v.bytes().all(|c| c.is_ascii_hexdigit()))
        .map_or("", |(_, v)| v)
}
fn set_cookie(cfg: &Config, r: &mut Response, key: &str, token: &str, age: u32) {
    let secure = if cfg.origin.starts_with("https:") {
        "; Secure"
    } else {
        ""
    };
    r.headers_mut().append(
        header::SET_COOKIE,
        format!("{key}={token}; Path=/; Max-Age={age}; HttpOnly; SameSite=Lax{secure}")
            .parse()
            .unwrap(),
    );
}
async fn view(State(cfg): State<App>, uri: Uri, h: HeaderMap) -> Response {
    run(move || {
        let mut db = store::open(&cfg)?;
        let tx = db.transaction()?;
        let path = uri.path();
        let mut p = Page {
            cfg: &cfg,
            tab: path,
            username: String::new(),
            csrf: String::new(),
            data: Workspace::default(),
            build: Build::default(),
            public: PublicBuild::default(),
            blank: Item::default(),
            purchase: Purchase::default(),
            stages: &STAGES,
            subtotal: String::new(),
            priced: 0,
            connected: false,
            admin: false,
            panel: Default::default(),
            slug: String::new(),
            account: Default::default(),
            notice: uri.query() == Some("sent"),
            discoverable: false,
            search: Default::default(),
            cards: vec![],
            handle: String::new(),
        };
        if matches!(path, "/" | "/explore") {
            p.discoverable = true;
            p.cards = p.search.browse(&tx, &uri)?;
            if path == "/" && auth::lookup(&tx, cookie(&h, "sy_session"))?.is_none() {
                p.csrf = cookie(&h, "sy_form").into();
                if p.csrf.is_empty() {
                    p.csrf = id()
                }
                let mut res = Html(p.render()?).into_response();
                set_cookie(&cfg, &mut res, "sy_form", &p.csrf, 1800);
                return Ok(res);
            }
        } else if let Some(profile) = path.strip_prefix("/@") {
            p.discoverable = true;
            if let Some((handle, slug)) = profile.split_once('/') {
                let Some(build) = crate::community::detail(&tx, handle, slug)? else {
                    return Ok(StatusCode::NOT_FOUND.into_response());
                };
                p.tab = "public";
                p.public = build;
                p.slug = slug.into();
                if let Some(s) = auth::lookup(&tx, cookie(&h, "sy_session"))?
                    && s.username != p.public.handle
                {
                    p.csrf = s.csrf;
                }
            } else {
                p.cards = crate::community::cards(&tx, profile)?;
                if p.cards.is_empty() {
                    return Ok(StatusCode::NOT_FOUND.into_response());
                }
                p.handle = profile.to_ascii_lowercase();
                p.tab = "profile";
            }
        } else if let Some(token) = path.strip_prefix("/share/") {
            let Some(public) = store::shared(&tx, token)? else {
                return Ok(StatusCode::NOT_FOUND.into_response());
            };
            p.tab = "public";
            p.public = public;
        } else if !matches!(
            path,
            "/admin"
                | "/settings"
                | "/recover"
                | "/dashboard"
                | "/connections"
                | "/register"
                | "/builds"
                | "/inventory"
                | "/acquisitions"
        ) && !path.starts_with("/builds/")
        {
            return Ok(StatusCode::NOT_FOUND.into_response());
        } else if let Some(s) = auth::lookup(&tx, cookie(&h, "sy_session"))? {
            if matches!(path, "/recover" | "/register") {
                return Ok(Redirect::to("/builds").into_response());
            }
            if path == "/dashboard" {
                p.tab = "/builds";
            }
            if path == "/settings" {
                p.account = crate::account::settings(&tx, s.owner)?;
            }
            p.admin = crate::admin::is_admin(&tx, s.owner)?;
            if path == "/admin" {
                if !p.admin {
                    return Ok(StatusCode::FORBIDDEN.into_response());
                }
                p.panel = crate::admin::panel(&tx)?;
            }
            p.username = s.username;
            p.csrf = s.csrf;
            p.connected = path == "/connections"
                && tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM mcp_tokens WHERE owner=?)",
                    [s.owner],
                    |r| r.get(0),
                )?;
            p.data = store::workspace(&tx, s.owner)?;
            if let Some(key) = path.strip_prefix("/builds/") {
                let Some(pos) = p.data.builds.iter().position(|b| b.id == key) else {
                    return Ok(StatusCode::NOT_FOUND.into_response());
                };
                p.build = p.data.builds.remove(pos);
                p.tab = "detail";
                let mut sum = 0;
                for i in p.data.items.iter().filter(|i| i.build == key) {
                    if let Some(v) = price(&i.cost)? {
                        sum += v;
                        p.priced += 1
                    }
                }
                p.subtotal = amount((p.priced > 0).then_some(sum));
            }
        } else {
            if !(path == "/recover" && cfg.sendmail.is_some()
                || path == "/register" && cfg.registration)
            {
                return Ok(Redirect::to("/").into_response());
            }
            p.csrf = cookie(&h, "sy_form").into();
            if p.csrf.is_empty() {
                p.csrf = id()
            }
            let mut r = Html(p.render()?).into_response();
            set_cookie(&cfg, &mut r, "sy_form", &p.csrf, 1800);
            return Ok(r);
        }
        Ok(Html(p.render()?).into_response())
    })
    .await
}
async fn change(
    State(cfg): State<App>,
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>,
    h: HeaderMap,
    axum::Form(f): axum::Form<Form>,
) -> Response {
    if !cfg.limits.allow(peer.ip(), &h, Some(&f)) {
        return cfg.limits.rejected();
    }
    if !h.get("origin").is_some_and(|v| v == cfg.origin.as_str()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    run(move || {
        let mut db = store::open(&cfg)?;
        let secret = cookie(&h, "sy_session");
        let csrf = value(&f, "csrf");
        let action = value(&f, "action");
        static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
        let _permit=if matches!(action,"login"|"register"|"request_registration"|"request_reset"|"reset"|"attach_email"|"delete_account"|"change_password"){
            let Ok(permit)=LIMIT.try_acquire() else{return Ok(cfg.limits.rejected())};
            Some(permit)
        }else{None};
        if matches!(action, "login" | "register" | "request_registration" | "request_reset" | "reset") {
            if csrf.is_empty()
                || csrf != cookie(&h, "sy_form")
                || auth::lookup(&db, secret)?.is_some()
            {
                return Ok(StatusCode::FORBIDDEN.into_response());
            }
            if matches!(action,"request_registration"|"request_reset"){
                let (purpose,dest)=if action=="request_reset"{("reset","/recover?sent")}else{("register","/register?sent")};
                crate::account::send(&db,&cfg,&f,purpose,None)?;
                return Ok(Redirect::to(dest).into_response())
            }
            if action=="reset"{
                require(cfg.sendmail.is_some(),"Email is disabled.")?;
                crate::account::reset(&mut db,&f)?;
                return Ok(Redirect::to("/").into_response())
            }
            let token = auth::authenticate(&mut db, &cfg, &f, action == "register")?;
            let mut r = Redirect::to("/builds").into_response();
            set_cookie(&cfg, &mut r, "sy_session", &token, cfg.session_hours * 3600);
            set_cookie(&cfg, &mut r, "sy_form", "", 0);
            return Ok(r);
        }
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let Some(s) = auth::lookup(&tx, secret)? else {
            return Ok(StatusCode::UNAUTHORIZED.into_response());
        };
        if csrf != s.csrf {
            return Ok(StatusCode::FORBIDDEN.into_response());
        }
        if matches!(action,"attach_email"|"delete_account"|"change_password"){
            auth::confirm(&tx,&s.username,&f)?;
        }
        let res = if action=="report"{
            crate::admin::report(&tx,s.owner,&f)?;
            Redirect::to("/dashboard?reported").into_response()
        }else if action.starts_with("admin_"){
            if !crate::admin::is_admin(&tx,s.owner)?{return Ok(StatusCode::FORBIDDEN.into_response())}
            if action=="admin_invite"{
                let code=crate::admin::invite(&tx,s.owner)?;
                Html(format!(r#"<!doctype html><title>Invitation</title><link rel="stylesheet" href="/static/style.css"><section><h2>Invitation</h2><label>Single use / expires in seven days<input readonly value="{code}"></label><a href="/admin">Return to administration</a></section>"#)).into_response()
            }else{
                crate::admin::manage(&tx,s.owner,&f)?;
                Redirect::to("/admin").into_response()
            }
        }else if action=="export_account"{
            ([(header::CONTENT_TYPE,"application/json"),(header::CONTENT_DISPOSITION,"attachment; filename=scrapyard-account.json")],crate::account::export(&tx,&cfg,&s)?).into_response()
        }else if action=="attach_email"{
            crate::account::send(&tx,&cfg,&f,"attach",Some(s.owner))?;
            Redirect::to("/settings?sent").into_response()
        }else if action=="verify_email"{
            crate::account::verify(&tx,&f,s.owner,"attach")?;
            Redirect::to("/settings").into_response()
        }else if action=="other_sessions"{
            tx.execute("DELETE FROM sessions WHERE owner=? AND digest<>?",rusqlite::params![s.owner,auth::digest(secret)])?;
            Redirect::to("/settings").into_response()
        }else if matches!(action,"delete_account"|"change_password"){
            if action=="delete_account"{crate::account::erase(&tx,&s,&f)?;}
            else{
                let pass=f.get("new_password").cloned().unwrap_or_default();
                let hash=auth::password_hash(&Form::from([("password".into(),pass)]))?;
                tx.execute("UPDATE users SET password_hash=? WHERE id=?",rusqlite::params![hash,s.owner])?;
                crate::account::invalidate(&tx,s.owner)?;
            }
            let mut r=Redirect::to("/").into_response();
            set_cookie(&cfg,&mut r,"sy_session","",0);r
        }else if action == "issue_token" {
            let token=format!("sy_{}{}",id(),id());
            require(tx.execute("INSERT OR IGNORE INTO mcp_tokens(owner,digest) VALUES(?,?)",rusqlite::params![s.owner,auth::digest(&token)])?==1,"Revoke the active token first.")?;
            Html(format!(r#"<!doctype html><html lang="en"><meta name="viewport" content="width=device-width, initial-scale=1"><title>MCP token</title><link rel="stylesheet" href="/static/style.css"><main><section><h2>MCP token</h2><p>Copy this secret now. It will only appear once. Save it in your client's secret store and keep it out of chats.</p><label>SCRAPYARD_TOKEN<input readonly value="{token}"></label><a href="/connections">Return to connections</a></section></main></html>"#)).into_response()
        } else if action=="revoke_token" {
            tx.execute("DELETE FROM mcp_tokens WHERE owner=?", [s.owner])?;
            Redirect::to("/connections").into_response()
        } else if action == "logout" {
            auth::logout(&tx, secret)?;
            let mut r = Redirect::to("/").into_response();
            set_cookie(&cfg, &mut r, "sy_session", "", 0);
            r
        } else {
            Redirect::to(&store::mutate(&tx, s.owner, &f, &cfg)?).into_response()
        };
        tx.commit()?;
        Ok(res)
    })
    .await
}
