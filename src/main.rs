use clap::Parser;
use scrapyard::{model::*, store, web};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Options::parse();
    let mut cfg: Config = toml::from_str(&std::fs::read_to_string(&args.config)?)?;
    if let Some(db) = args.db {
        cfg.database = db
    }
    if let Command::Bootstrap { user } = args.command {
        cfg.validate()?;
        store::init(&cfg)?;
        let mut password = String::new();
        std::io::stdin().read_line(&mut password)?;
        let form = Form::from([
            (
                "password".into(),
                password.trim_end_matches(['\n', '\r']).into(),
            ),
            ("username".into(), user),
        ]);
        return scrapyard::auth::bootstrap(&mut store::open(&cfg)?, &form);
    }
    if let Command::Promote { user } = args.command {
        cfg.validate()?;
        store::init(&cfg)?;
        return scrapyard::admin::promote(&store::open(&cfg)?, &user);
    }
    if let Command::Export { user, output } = args.command {
        cfg.display_font = std::env::var_os("SCRAPYARD_EXPORT_FONT")
            .map(Into::into)
            .or_else(|| {
                args.config
                    .with_file_name("export.woff2")
                    .try_exists()
                    .unwrap_or(false)
                    .then(|| args.config.with_file_name("export.woff2"))
            });
        cfg.validate()?;
        return scrapyard::export::catalogue(&cfg, &user, &output);
    }
    if let Command::Serve { bind, origin } = args.command {
        if let Some(v) = bind {
            cfg.bind = v
        }
        if let Some(v) = origin {
            cfg.origin = v
        }
        if let Some(v) = std::env::var_os("SCRAPYARD_DISPLAY_FONT") {
            cfg.display_font = Some(v.into())
        }
        cfg.validate()?;
        store::init(&cfg)?;
        let listener = tokio::net::TcpListener::bind(&cfg.bind).await?;
        println!("{} {}", cfg.name, cfg.origin);
        axum::serve(
            listener,
            web::app(cfg)?.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(shutdown())
        .await?;
    } else {
        cfg.validate()?;
        store::ready(&cfg, true)?
    }
    Ok(())
}

async fn shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("Install SIGTERM handler");
        tokio::select! {_ = tokio::signal::ctrl_c()=>(), _=term.recv()=>()}
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
