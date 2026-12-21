use scrapyard::{community::Search, model::Config, store};
#[test]
fn search_preserves_query_between_pages() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let mut cfg: Config = toml::from_str(include_str!("../config/scrapyard.toml"))?;
    cfg.database = root.path().join("catalogue");
    store::init(&cfg)?;
    let db = store::open(&cfg)?;
    db.execute("INSERT INTO users VALUES(1,'user','unused')", [])?;
    for i in 1..=21 {
        db.execute(
            "INSERT INTO builds VALUES(1,?1,'A & B','Testing','',?1)",
            [i.to_string()],
        )?;
        db.execute(
            "INSERT INTO publications(owner,build,slug,listed) VALUES(1,?1,?1,1)",
            [i.to_string()],
        )?;
    }
    let mut search = Search::default();
    let first = search.browse(&db, &"/explore?q=A+%26+B".parse()?)?;
    assert_eq!(first.len(), 20);
    let mut second = Search::default();
    let last = second.browse(&db, &search.next.parse()?)?;
    assert_eq!(last.len(), 1);
    assert_eq!(second.query, "A & B");
    assert!(!first.iter().any(|c| c.slug == last[0].slug));
    assert!(second.next.is_empty());
    assert_eq!(
        Search::default()
            .browse(&db, &second.previous.parse()?)?
            .len(),
        20
    );
    Ok(())
}
