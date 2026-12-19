use scrapyard::{model::*, store};
#[test]
fn prices_are_exact() {
    for (input, expected) in [
        ("", None),
        ("0", Some(0)),
        ("5.09", Some(509)),
        ("1.5", Some(150)),
        ("425", Some(42500)),
    ] {
        assert_eq!(price(input).unwrap(), expected);
        assert_eq!(price(&amount(expected)).unwrap(), expected);
    }
    for invalid in ["-1", "1.234", "1e3", "NaN", "3,00", "1000000000"] {
        assert!(price(invalid).is_err())
    }
}
#[test]
fn ownership_and_database_guards() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let mut cfg: Config = toml::from_str(include_str!("../config/scrapyard.toml"))?;
    cfg.database = temp.path().join("test.sqlite3");
    store::init(&cfg)?;
    let db = store::open(&cfg)?;
    db.execute_batch(
        "INSERT INTO users VALUES(1,'one',''),(2,'two','');
INSERT INTO acquisitions VALUES(1,'lot','Example',14000,'');
INSERT INTO builds VALUES(1,'rig','Machine','Planning','',NULL);
INSERT INTO items VALUES(2,'part','Board','Motherboard',NULL,'',NULL);",
    )?;
    for sql in [
        "INSERT INTO assignments VALUES(1,'part','rig')",
        "INSERT INTO assignments VALUES(2,'part','rig')",
        "UPDATE items SET acquisition='lot'",
    ] {
        assert!(db.execute(sql, []).is_err())
    }
    cfg.currency = "EUR".into();
    assert!(store::init(&cfg).is_err());
    cfg.origin = "http://example.com".into();
    assert!(cfg.validate().is_err());
    Ok(())
}
