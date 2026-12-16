use scrapyard::{
    compatibility::{self, Finding},
    exchange, integrations,
    model::*,
    planner,
    store::Store,
    web,
};
fn fixture() -> Bundle {
    exchange::decode(include_str!("../data/demo.json"), "json").unwrap()
}
fn config() -> Config {
    Config::load(std::path::Path::new("config/scrapyard.toml")).unwrap()
}
fn request() -> planner::Request {
    planner::Request {
        budget: Money {
            minor: 40000,
            currency: "USD".into(),
        },
        workload: "ci".into(),
        location: None,
        min_ram_gib: None,
        min_vram_gib: None,
        max_power_w: None,
    }
}
fn rule(v: &[Finding], name: &str, status: Status) -> bool {
    v.iter().any(|f| f.rule == name && f.status == status)
}
#[test]
fn migration_restart_and_idempotence() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("yard.db");
    let f = fixture();
    {
        let mut s = Store::open(&path).unwrap();
        s.import(&f).unwrap();
        s.import(&f).unwrap();
        assert_eq!(s.export().unwrap().snapshots.len(), f.listings.len());
    }
    let mut s = Store::open(path).unwrap();
    assert_eq!(s.export().unwrap().components.len(), 8);
}
#[test]
fn future_database_refused() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("future.db");
    rusqlite::Connection::open(&p)
        .unwrap()
        .execute_batch("PRAGMA user_version=99")
        .unwrap();
    assert!(Store::open(p).is_err());
}
#[test]
fn atomic_import_broken_reference() {
    let mut s = Store::memory().unwrap();
    let mut b = fixture();
    b.inventory[0].component_id = "missing".into();
    assert!(s.import(&b).is_err());
    assert!(s.export().unwrap().components.is_empty());
}
#[test]
fn conflicting_id_rolls_back_new_entities() {
    let mut s = Store::memory().unwrap();
    s.import(&fixture()).unwrap();
    let mut b = fixture();
    let mut fresh = b.components[0].clone();
    fresh.id = "new".into();
    b.components.insert(0, fresh);
    b.components[1].model = "conflict".into();
    assert!(s.import(&b).is_err());
    assert!(!s.export().unwrap().components.iter().any(|c| c.id == "new"));
}
#[test]
fn price_and_state_snapshots_survive() {
    let mut s = Store::memory().unwrap();
    s.import(&fixture()).unwrap();
    let mut l = s.listing("prospect-cpu-6").unwrap();
    l.price.as_mut().unwrap().minor = 5000;
    s.revise_listing(l).unwrap();
    s.transition("prospect-cpu-6", State::Watching, "save".into())
        .unwrap();
    assert!(
        s.transition("prospect-cpu-6", State::Installed, "invalid".into())
            .is_err()
    );
    let b = s.export().unwrap();
    let hist: Vec<_> = b
        .snapshots
        .iter()
        .filter(|v| v.listing.id == "prospect-cpu-6")
        .collect();
    assert_eq!(hist.len(), 3);
    assert!(
        hist.iter()
            .any(|s| s.listing.price.as_ref().unwrap().minor == 5500)
    );
    assert_eq!(b.events.len(), 1);
}
#[test]
fn offers_are_not_sales() {
    let mut s = Store::memory().unwrap();
    s.import(&fixture()).unwrap();
    let before = s.listing("prospect-cpu-6").unwrap();
    s.record_offer(
        &before.id,
        Money {
            minor: 4500,
            currency: "USD".into(),
        },
        Some("Awaiting response".into()),
    )
    .unwrap();
    assert_eq!(s.listing(&before.id).unwrap(), before);
    assert_eq!(s.export().unwrap().offers.len(), 1);
    assert!(
        s.record_offer(
            &before.id,
            Money {
                minor: -1,
                currency: "USD".into()
            },
            None
        )
        .is_err()
    );
}
#[test]
fn all_formats_roundtrip_full_histories() {
    let mut s = Store::memory().unwrap();
    s.import(&fixture()).unwrap();
    s.record_offer(
        "prospect-cpu-6",
        Money {
            minor: 4500,
            currency: "USD".into(),
        },
        Some("=not a formula,\nquoted text".into()),
    )
    .unwrap();
    let b = s.export().unwrap();
    for format in ["json", "yaml", "csv"] {
        let encoded = exchange::encode(&b, format).unwrap();
        assert_eq!(exchange::decode(&encoded, format).unwrap(), b);
        let mut fresh = Store::memory().unwrap();
        fresh
            .import(&exchange::decode(&encoded, format).unwrap())
            .unwrap();
        assert_eq!(fresh.export().unwrap(), b);
    }
}
#[test]
fn malformed_data_rejected() {
    assert!(exchange::decode("schema_version: 99", "yaml").is_err());
    let mut b = fixture();
    b.listings[0].url = "javascript:alert(1)".into();
    assert!(b.validate().is_err());
    b = fixture();
    b.listings[0].shipping.as_mut().unwrap().currency = "EUR".into();
    assert!(b.validate().is_err());
    b = fixture();
    b.listings[0].quantity = 0;
    assert!(b.validate().is_err());
    assert!(exchange::decode("{\"typo\":1}", "json").is_err());
}
#[test]
fn socket_and_bios_are_independent() {
    let mut b = fixture();
    b.components[0].specs.socket = Some("LGA2011".into());
    let f = compatibility::validate(&b.components.iter().collect::<Vec<_>>());
    assert!(rule(&f, "cpu.socket", Status::Incompatible));
    assert!(rule(&f, "cpu.bios", Status::Compatible));
    b.components[0].specs.socket = Some("AM4".into());
    b.components[1].specs.bios_supported_cpus = None;
    assert!(rule(
        &compatibility::validate(&b.components.iter().collect::<Vec<_>>()),
        "cpu.bios",
        Status::Unknown
    ));
}
#[test]
fn rdimm_not_interchangeable_with_udimm() {
    let mut b = fixture();
    b.components[2].specs.memory_type = Some("rdimm".into());
    assert!(rule(
        &compatibility::validate(&b.components.iter().collect::<Vec<_>>()),
        "memory.buffering",
        Status::Incompatible
    ));
}
#[test]
fn dimm_capacity_and_slots_count_physical_units() {
    let b = fixture();
    let mut parts = b.components.iter().collect::<Vec<_>>();
    parts.extend(std::iter::repeat_n(&b.components[2], 4));
    let f = compatibility::validate(&parts);
    assert!(rule(&f, "memory.slots", Status::Incompatible));
    assert!(rule(&f, "memory.capacity", Status::Incompatible));
}
#[test]
fn gpu_clearance_and_psu_headroom() {
    let mut b = fixture();
    b.components[5].specs.gpu_clearance_mm = Some(200);
    b.components[4].specs.psu_w = Some(300);
    let f = compatibility::validate(&b.components.iter().collect::<Vec<_>>());
    assert!(rule(&f, "gpu.clearance", Status::Incompatible));
    assert!(rule(&f, "psu.capacity_125_percent", Status::Incompatible));
}
#[test]
fn missing_specs_never_green() {
    let mut b = fixture();
    b.components[0].specs = Specs::default();
    let f = compatibility::validate(&b.components.iter().collect::<Vec<_>>());
    assert_eq!(compatibility::aggregate(&f), Status::Unknown);
    assert!(
        f.iter()
            .filter(|f| matches!(f.status, Status::Unknown | Status::Conditional))
            .all(|f| f.verify.as_ref().is_some_and(|s| !s.is_empty()))
    );
}
#[test]
fn cpu_board_ram_is_not_complete() {
    let b = fixture();
    let f = compatibility::validate(&b.components[..3].iter().collect::<Vec<_>>());
    assert!(rule(&f, "required.Storage", Status::Unknown));
    assert!(rule(&f, "required.Psu", Status::Unknown));
    assert!(rule(&f, "required.Cooler", Status::Unknown));
}
#[test]
fn planner_reuses_owned_and_totals_shipping() {
    let p = planner::plan(&fixture(), &config(), &request()).unwrap();
    let best = &p.candidates[0];
    assert!(best.requirements_met);
    assert_eq!(best.acquisition.minor, 20000);
    assert_eq!(
        best.bom.iter().filter(|i| i.origin == "inventory").count(),
        2
    );
    assert_eq!(best.status, Status::Unknown);
    assert!(p.exclusions.iter().any(|e| e.contains("unidentified")));
}
#[test]
fn planner_excludes_auctions_unknown_shipping_and_installed() {
    let mut b = fixture();
    b.listings[0].shipping = None;
    b.inventory[0].system = Some("other-host".into());
    let p = planner::plan(&b, &config(), &request()).unwrap();
    assert!(p.candidates.iter().all(|c| !c.requirements_met));
    assert!(p.exclusions.iter().any(|e| e.contains("shipping unknown")));
    assert!(
        p.candidates
            .iter()
            .all(|c| !c.bom.iter().any(|i| i.source_id == "owned-case-atx"))
    );
}
#[test]
fn planner_budgets_currency_and_location() {
    let mut r = request();
    r.budget.minor = 100;
    let p = planner::plan(&fixture(), &config(), &r).unwrap();
    assert!(
        p.candidates
            .iter()
            .all(|c| c.acquisition.minor <= 100 && !c.requirements_met)
    );
    r.budget.currency = "EUR".into();
    assert!(planner::plan(&fixture(), &config(), &r).is_err());
    r = request();
    r.location = Some("Seattle".into());
    assert!(
        planner::plan(&fixture(), &config(), &r)
            .unwrap()
            .candidates
            .iter()
            .all(|c| !c.requirements_met)
    );
}
#[test]
fn planner_bounded_and_deterministic() {
    let mut c = config();
    c.search_limit = 3;
    let a = planner::plan(&fixture(), &c, &request()).unwrap();
    let b = planner::plan(&fixture(), &c, &request()).unwrap();
    assert!(a.truncated);
    assert_eq!(a.searched, 3);
    assert_eq!(a.candidates, b.candidates);
}
#[test]
fn planner_inference_memory_quantities() {
    let mut r = request();
    r.budget.minor = 60000;
    r.workload = "inference".into();
    let p = planner::plan(&fixture(), &config(), &r).unwrap();
    let best = &p.candidates[0];
    assert!(best.requirements_met);
    assert!(best.ram_gib.is_some_and(|n| n >= 32));
    assert_eq!(best.vram_gib, Some(24));
    assert!(
        best.bom
            .iter()
            .any(|b| b.component_id == "ram-16" && b.quantity == 2)
    );
}
#[test]
fn duplicate_detection_is_only_a_review_signal() {
    let mut b = fixture();
    let mut l = b.listings[0].clone();
    l.id = "cross-post".into();
    l.url = "https://example.com/cross-post".into();
    b.listings.push(l);
    assert_eq!(
        integrations::duplicate_candidates(&b)
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
#[test]
fn exact_decimal_money_and_html_escape() {
    for (s, n) in [("0", 0), ("60", 6000), ("1.2", 120), ("1.23", 123)] {
        assert_eq!(web::parse_amount(s).unwrap(), n);
    }
    for s in ["-1", "NaN", "1.001", "1e3", "99999999999999999999999"] {
        assert!(web::parse_amount(s).is_err());
    }
    assert_eq!(web::escape("<script>\"&"), "&lt;script&gt;&quot;&amp;");
}
#[test]
fn mcp_stdio_tools_and_no_mutation() {
    let mut s = Store::memory().unwrap();
    s.import(&fixture()).unwrap();
    let before = s.export().unwrap();
    let input=b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"inventory_list\",\"arguments\":{}}}\n";
    let mut out = vec![];
    integrations::mcp(&input[..], &mut out, &mut s, &config()).unwrap();
    let output = String::from_utf8(out).unwrap();
    assert_eq!(output.lines().count(), 2);
    assert!(output.contains("owned-case-atx"));
    assert_eq!(before, s.export().unwrap());
}

#[test]
fn saved_builds_validate_money_and_references() {
    let mut b = fixture();
    let r = request();
    let candidate = planner::plan(&b, &config(), &r)
        .unwrap()
        .candidates
        .remove(0);
    let build = SavedBuild {
        id: "saved-test".into(),
        created_at: now(),
        request: r,
        candidate,
    };
    b.builds.push(build);
    let mut bad = b.clone();
    bad.builds[0].candidate.acquisition.minor += 1;
    assert!(bad.validate().is_err());
    bad = b.clone();
    bad.builds[0].candidate.bom[0].source_id = "missing".into();
    let mut db = Store::memory().unwrap();
    assert!(db.import(&bad).is_err());
    assert!(db.export().unwrap().components.is_empty());
    db.import(&b).unwrap();
}

#[test]
fn explicit_minimum_cannot_lower_workload_requirements() {
    let mut r = request();
    r.workload = "inference".into();
    r.min_vram_gib = Some(0);
    let p = planner::plan(&fixture(), &config(), &r).unwrap();
    assert!(
        p.candidates
            .iter()
            .all(|c| !c.requirements_met || c.vram_gib.is_some_and(|n| n >= 24))
    );
}

#[test]
fn historical_build_backup_survives_corrected_source_identification() {
    let mut db = Store::memory().unwrap();
    let mut b = fixture();
    let candidate = planner::plan(&b, &config(), &request())
        .unwrap()
        .candidates
        .remove(0);
    b.builds.push(SavedBuild {
        id: "historical".into(),
        created_at: now(),
        request: request(),
        candidate,
    });
    db.import(&b).unwrap();
    let mut listing = db.listing("prospect-cpu-6").unwrap();
    listing.component_id = None;
    db.revise_listing(listing).unwrap();
    let backup = db.export().unwrap();
    let mut restored = Store::memory().unwrap();
    restored.import(&backup).unwrap();
    assert_eq!(restored.export().unwrap(), backup);
}

#[test]
fn regression_shared_connector_shortage_survives_unknown_load() {
    let mut b = fixture();
    for part in &mut b.components {
        match part.kind {
            Kind::Cooler => part.specs.required_connectors = Some(vec!["SATA-power".into()]),
            Kind::Cpu => part.specs.required_connectors = None,
            _ => {}
        }
    }
    let check = |b: &Bundle| compatibility::validate(&b.components.iter().collect::<Vec<_>>());
    assert!(rule(&check(&b), "psu.connectors", Status::Incompatible));
    assert!(
        planner::plan(&b, &config(), &request())
            .unwrap()
            .candidates
            .iter()
            .all(|c| !c.missing.is_empty())
    );
    b.components
        .iter_mut()
        .find(|p| p.kind == Kind::Psu)
        .unwrap()
        .specs
        .connectors
        .as_mut()
        .unwrap()
        .push("SATA-power".into());
    let findings = check(&b);
    assert!(!rule(&findings, "psu.connectors", Status::Incompatible));
    assert!(rule(&findings, "psu.connectors", Status::Unknown));
}

#[test]
fn regression_partial_power_enforces_lower_bound() {
    let mut b = fixture();
    b.components
        .iter_mut()
        .find(|p| p.kind == Kind::Cooler)
        .unwrap()
        .specs
        .power_w = None;
    let plan = |limit| {
        planner::plan(
            &b,
            &config(),
            &planner::Request {
                max_power_w: Some(limit),
                ..request()
            },
        )
        .unwrap()
    };
    let over = plan(100);
    assert!(!over.candidates.is_empty());
    assert!(over.candidates.iter().all(|c| !c.missing.is_empty()));
    let boundary = plan(111);
    let c = &boundary.candidates[0];
    assert!(c.missing.is_empty());
    assert_eq!(c.estimated_power_w, None);
    assert!(!c.requirements_met);
}

#[test]
fn regression_partial_power_requires_psu_headroom() {
    let mut b = fixture();
    b.components.retain(|p| p.kind != Kind::Gpu);
    for p in &mut b.components {
        match p.kind {
            Kind::Cooler => p.specs.power_w = None,
            Kind::Psu => p.specs.psu_w = Some(138),
            _ => {}
        }
    }
    let findings = compatibility::validate(&b.components.iter().collect::<Vec<_>>());
    assert!(rule(
        &findings,
        "psu.capacity_125_percent",
        Status::Incompatible
    ));
}

#[test]
fn regression_missing_specs_serialize_as_null() {
    for (kind, field) in [
        (Kind::Memory, "ram_gib"),
        (Kind::Cpu, "cores"),
        (Kind::Storage, "storage_gib"),
        (Kind::Gpu, "vram_gib"),
    ] {
        let mut b = fixture();
        let specs = &mut b
            .components
            .iter_mut()
            .find(|p| p.kind == kind)
            .unwrap()
            .specs;
        match kind {
            Kind::Cpu => specs.cores = None,
            Kind::Gpu => specs.vram_gib = None,
            _ => specs.capacity_gib = None,
        }
        let mut r = request();
        if kind == Kind::Gpu {
            r.workload = "inference".into();
            r.budget.minor = 200000;
        }
        let plan = planner::plan(&b, &config(), &r).unwrap();
        let c = &plan.candidates[0];
        assert!(c.missing.is_empty());
        assert!(!c.requirements_met);
        let json = serde_json::to_value(c).unwrap();
        assert_eq!(json.get(field), Some(&serde_json::Value::Null), "{field}");
    }
}
