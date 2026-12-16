use scrapyard::{compatibility, exchange, model::*};

fn fixture() -> Bundle {
    exchange::decode(include_str!("../data/demo.json"), "json").unwrap()
}

fn record(supported: bool) -> BiosSupport {
    BiosSupport {
        cpu_id: "cpu-6".into(),
        version: "fixture-v1".into(),
        supported,
        evidence: Evidence {
            source: format!("Synthetic board manual {supported}"),
            observed_at: "2026-12-15T00:00:00Z".into(),
            quality: Quality::Advertised,
            note: String::new(),
        },
    }
}

fn status(cpu: &Component, board: &Component) -> Status {
    compatibility::validate(&[cpu, board])
        .into_iter()
        .find(|f| f.rule == "bios.installed_version")
        .unwrap()
        .status
}

#[test]
fn exact_firmware_evidence_only() {
    let b = fixture();
    let cpu = &b.components[0];
    let mut board = b.components[1].clone();
    assert_eq!(status(cpu, &board), Status::Unknown);
    board.specs.bios_support.push(record(true));
    assert_eq!(status(cpu, &board), Status::Compatible);
    board.specs.bios_version = Some("fixture-v2".into());
    assert_eq!(status(cpu, &board), Status::Unknown);
    board.specs.bios_version = None;
    assert_eq!(status(cpu, &board), Status::Unknown);
    board.specs.bios_version = Some("fixture-v1".into());
    board.specs.bios_support.push(record(false));
    assert_eq!(status(cpu, &board), Status::Unknown);
    board.specs.bios_support[0].cpu_id = "other".into();
    assert_eq!(status(cpu, &board), Status::Incompatible);
    board.specs.bios_support[1].evidence.quality = Quality::Estimated;
    assert_eq!(status(cpu, &board), Status::Unknown);
}

#[test]
fn matrix_requires_valid_provenance_and_round_trips() {
    let mut b = fixture();
    b.components[1].specs.bios_support.push(record(false));
    b.validate().unwrap();
    let json = serde_json::to_string(&b).unwrap();
    let restored = exchange::decode(&json, "json").unwrap();
    assert_eq!(restored.components, b.components);
    b.components[1].specs.bios_support[0]
        .evidence
        .source
        .clear();
    assert!(b.validate().is_err());
}
