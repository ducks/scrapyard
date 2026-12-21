use scrapyard::{export, model::Config, store};
use std::fs;
#[test]
fn catalogue_is_public_only_and_refreshable() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut cfg: Config = toml::from_str(include_str!("../config/scrapyard.toml"))?;
    cfg.database = dir.path().join("accounts.sqlite3");
    cfg.catalogue_url = Some("https://example.org/gear/".into());
    let out = dir.path().join("site");
    store::init(&cfg)?;
    let db = store::open(&cfg)?;
    db.execute_batch("INSERT INTO users VALUES(1,'one','secret'),(2,'two','secret');
    INSERT INTO builds VALUES(1,'id1','../<script>','Planning','<script>','unlisted-token'),
    (1,'id2','personal','Planning','private',NULL),(2,'id3','unrelated','Planning','foreign','another-token');
    INSERT INTO publications(owner,build,slug,listed) VALUES(1,'id1','example',1),(2,'id3','other',1);
    INSERT INTO builds VALUES(1,'id4','link-only','Planning','hidden','old-link');
    INSERT INTO items VALUES(1,'unit','Example board','Motherboard',45678,'private note',NULL),
    (1,'loose','spare','Memory',NULL,'',NULL);
    INSERT INTO assignments VALUES(1,'unit','id1');")?;
    export::catalogue(&cfg, "one", &out)?;
    assert!(!out.join("display.woff2").exists());
    let font = dir.path().join("fixture.woff2");
    fs::write(&font, b"wOF2-test")?;
    cfg.display_font = Some(font);
    export::catalogue(&cfg, "one", &out)?;
    assert_eq!(fs::read(out.join("display.woff2"))?, b"wOF2-test");
    assert!(fs::read_to_string(out.join("style.css"))?.contains("url(display.woff2)"));
    let index = fs::read_to_string(out.join("index.html"))?;
    let file = index
        .split("href=\"")
        .filter_map(|v| v.split('"').next())
        .find(|v| v.starts_with("build-"))
        .unwrap();
    let detail = fs::read_to_string(out.join(file))?;
    assert!(detail.contains("Example board"));
    assert!(index.contains(r#"rel="canonical" href="https://example.org/gear/""#));
    assert!(detail.contains(&format!(
        r#"property="og:url" content="https://example.org/gear/{file}""#
    )));
    for html in [&index, &detail] {
        assert!(
            html.contains(r#"property="og:image" content="https://example.org/gear/preview.png""#)
        );
        assert!(html.contains(r#"name="twitter:card" content="summary_large_image""#));
        assert!(html.contains(r#"name="description""#));
    }
    assert!(out.join("preview.png").exists());
    for private in [
        "private",
        "personal",
        "unrelated",
        "foreign",
        "unlisted-token",
        "link-only",
        "secret",
        "spare",
        "45678",
        "456.78",
        "<script>",
        "href=\"/",
        "src=\"/",
    ] {
        assert!(
            !index.contains(private) && !detail.contains(private),
            "{private}"
        );
    }
    assert!(export::catalogue(&cfg, "unknown", &out).is_err());
    db.execute("UPDATE builds SET share=NULL WHERE owner=1", [])?;
    export::catalogue(&cfg, "one", &out)?;
    assert!(!out.join(file).exists());
    assert!(fs::read_to_string(out.join("index.html"))?.contains("No public builds"));
    fs::write(out.join("manual.txt"), "preserve")?;
    assert!(export::catalogue(&cfg, "one", &out).is_err());
    assert_eq!(fs::read_to_string(out.join("manual.txt"))?, "preserve");
    Ok(())
}
