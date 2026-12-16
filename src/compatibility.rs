use crate::model::*;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub rule: String,
    pub status: Status,
    pub explanation: String,
    pub verify: Option<String>,
}
fn finding(rule: &str, status: Status, text: impl Into<String>) -> Finding {
    let text = text.into();
    Finding {
        rule: rule.into(),
        status,
        explanation: text.clone(),
        verify: matches!(status, Status::Unknown | Status::Conditional).then_some(text),
    }
}
fn compare<T: PartialEq + std::fmt::Debug>(
    out: &mut Vec<Finding>,
    rule: &str,
    a: Option<T>,
    b: Option<T>,
) {
    out.push(match (a, b) {
        (Some(a), Some(b)) => finding(
            rule,
            if a == b {
                Status::Compatible
            } else {
                Status::Incompatible
            },
            format!("{a:?} versus {b:?}"),
        ),
        _ => finding(
            rule,
            Status::Unknown,
            format!("Verify {rule} from manufacturer documentation; specifications are incomplete"),
        ),
    });
}
fn member(out: &mut Vec<Finding>, rule: &str, value: Option<&str>, allowed: Option<&Vec<String>>) {
    out.push(match (value, allowed) {
        (Some(v), Some(a)) => finding(
            rule,
            if a.iter().any(|x| x == v) {
                Status::Compatible
            } else {
                Status::Incompatible
            },
            format!("{v}; supported: {}", a.join(", ")),
        ),
        _ => finding(
            rule,
            Status::Unknown,
            format!("Verify {rule}; support list or requirement is missing"),
        ),
    });
}
fn limit(out: &mut Vec<Finding>, rule: &str, used: Option<u64>, maximum: Option<u64>) {
    out.push(match (used, maximum) {
        (Some(a), Some(b)) => finding(
            rule,
            if a <= b {
                Status::Compatible
            } else {
                Status::Incompatible
            },
            format!("Required {a}; available {b}"),
        ),
        _ => finding(
            rule,
            Status::Unknown,
            format!("Verify {rule}; requirement or capacity is unknown"),
        ),
    });
}
fn installed_bios(board: &Specs, cpu: &str) -> Finding {
    let rule = "bios.installed_version";
    let Some(version) = board.bios_version.as_deref() else {
        return finding(
            rule,
            Status::Unknown,
            "Read the installed BIOS version and verify CPU support",
        );
    };
    let mut yes = false;
    let mut no = false;
    let mut sources = Vec::new();
    for row in &board.bios_support {
        if row.cpu_id != cpu
            || row.version != version
            || !matches!(
                row.evidence.quality,
                Quality::Measured | Quality::Advertised
            )
        {
            continue;
        }
        yes |= row.supported;
        no |= !row.supported;
        sources.push(row.evidence.source.as_str());
    }
    let detail = format!("CPU {cpu}, BIOS {version}, sources {}", sources.join(", "));
    match (yes, no) {
        (true, true) => finding(
            rule,
            Status::Unknown,
            format!("Resolve conflicting support records for {detail}"),
        ),
        (false, true) => finding(
            rule,
            Status::Incompatible,
            format!("Unsupported combination for {detail}"),
        ),
        (true, false) => finding(
            rule,
            Status::Compatible,
            format!("Support recorded for {detail}"),
        ),
        (false, false) => finding(
            rule,
            Status::Unknown,
            format!("Verify CPU {cpu} against the manufacturer matrix for BIOS {version}"),
        ),
    }
}

pub const ESSENTIAL: [Kind; 7] = [
    Kind::Cpu,
    Kind::Motherboard,
    Kind::Memory,
    Kind::Storage,
    Kind::Psu,
    Kind::Case,
    Kind::Cooler,
];
/// The known subtotal remains a lower bound when individual draws are missing.
pub(crate) fn power_load(parts: &[&Component]) -> (u64, bool) {
    let mut known = 0;
    let mut complete = true;
    for part in parts
        .iter()
        .filter(|p| !matches!(p.kind, Kind::Psu | Kind::Case))
    {
        match part.specs.power_w {
            Some(w) => known += u64::from(w),
            None => complete = false,
        }
    }
    (known, complete)
}

/// Inputs represent physical units, so repeated DIMMs count towards capacity and slots.
pub fn validate(parts: &[&Component]) -> Vec<Finding> {
    let mut out = Vec::new();
    let first = |kind| parts.iter().copied().find(|c| c.kind == kind);
    for k in ESSENTIAL {
        if first(k).is_none() {
            out.push(finding(
                &format!("required.{k:?}"),
                Status::Unknown,
                format!("Acquire or document a {k:?}; the machine is incomplete"),
            ));
        }
    }
    for k in [
        Kind::Cpu,
        Kind::Motherboard,
        Kind::Psu,
        Kind::Case,
        Kind::Cooler,
    ] {
        if parts.iter().filter(|c| c.kind == k).count() > 1 {
            out.push(finding(
                "topology",
                Status::Unknown,
                format!("Multiple {k:?} units: validate multi-socket/system topology manually"),
            ));
        }
    }
    if let (Some(cpu), Some(board)) = (first(Kind::Cpu), first(Kind::Motherboard)) {
        compare(
            &mut out,
            "cpu.socket",
            cpu.specs.socket.as_deref(),
            board.specs.socket.as_deref(),
        );
        member(
            &mut out,
            "cpu.chipset",
            board.specs.chipset.as_deref(),
            cpu.specs.supported_chipsets.as_ref(),
        );
        member(
            &mut out,
            "cpu.bios",
            Some(&cpu.id),
            board.specs.bios_supported_cpus.as_ref(),
        );
        out.push(installed_bios(&board.specs, &cpu.id));
    }
    let memory: Vec<_> = parts.iter().filter(|c| c.kind == Kind::Memory).collect();
    if let Some(board) = first(Kind::Motherboard) {
        for m in &memory {
            compare(
                &mut out,
                "memory.generation",
                m.specs.memory_generation.as_deref(),
                board.specs.memory_generation.as_deref(),
            );
            member(
                &mut out,
                "memory.buffering",
                m.specs.memory_type.as_deref(),
                board.specs.supported_memory_types.as_ref(),
            );
            if let (Some(speed), Some(max)) = (m.specs.speed_mts, board.specs.max_memory_speed_mts)
            {
                if speed > max {
                    out.push(finding(
                        "memory.speed",
                        Status::Conditional,
                        "DIMMs exceed board speed; verify supported JEDEC downclock profile",
                    ));
                }
            } else {
                out.push(finding(
                    "memory.speed",
                    Status::Unknown,
                    "Verify supported DIMM speed and JEDEC profiles",
                ));
            }
        }
        if !memory.is_empty() {
            let total: Option<u64> = memory
                .iter()
                .map(|c| c.specs.capacity_gib.map(u64::from))
                .sum();
            limit(
                &mut out,
                "memory.capacity",
                total,
                board.specs.max_memory_gib.map(u64::from),
            );
            limit(
                &mut out,
                "memory.slots",
                Some(memory.len() as u64),
                board.specs.memory_slots.map(u64::from),
            );
            out.push(finding("memory.population",Status::Unknown,"Verify CPU memory controller, ranks, channels and slot population order in the board manual"));
        }
        if let Some(case) = first(Kind::Case) {
            member(
                &mut out,
                "chassis.form_factor",
                board.specs.form_factor.as_deref(),
                case.specs.supported_form_factors.as_ref(),
            );
        }
        for storage in parts.iter().filter(|p| p.kind == Kind::Storage) {
            member(
                &mut out,
                "storage.interface",
                storage.specs.interface.as_deref(),
                board.specs.storage_interfaces.as_ref(),
            );
            out.push(finding("storage.topology",Status::Unknown,"Verify free ports, cables, boot support, drive mounting and any SAS HBA/backplane or NVMe lane sharing"));
        }
    }
    for pair in memory.windows(2) {
        compare(
            &mut out,
            "memory.mixed_type",
            pair[0].specs.memory_type.as_deref(),
            pair[1].specs.memory_type.as_deref(),
        );
    }
    if let Some(gpu) = first(Kind::Gpu) {
        if let Some(case) = first(Kind::Case) {
            limit(
                &mut out,
                "gpu.clearance",
                gpu.specs.length_mm.map(u64::from),
                case.specs.gpu_clearance_mm.map(u64::from),
            );
        }
        if let Some(board) = first(Kind::Motherboard) {
            limit(
                &mut out,
                "pcie.physical_lanes",
                gpu.specs.pcie_lanes.map(u64::from),
                board.specs.pcie_slot_lanes.map(u64::from),
            );
            out.push(finding("pcie.negotiation",Status::Conditional,"Verify physical slot width, electrical lane allocation, firmware and negotiated PCIe speed"));
        }
    }
    if let (Some(cooler), Some(cpu)) = (first(Kind::Cooler), first(Kind::Cpu)) {
        member(
            &mut out,
            "cooler.mount",
            cpu.specs.socket.as_deref(),
            cooler.specs.cooler_sockets.as_ref(),
        );
        if let Some(board) = first(Kind::Motherboard) {
            compare(
                &mut out,
                "cooler.ilm",
                cooler.specs.ilm.as_deref(),
                board.specs.ilm.as_deref(),
            );
        }
        if let Some(case) = first(Kind::Case) {
            limit(
                &mut out,
                "cooler.clearance",
                cooler.specs.height_mm.map(u64::from),
                case.specs.cooler_clearance_mm.map(u64::from),
            );
        }
        out.push(finding("cooler.airflow",Status::Unknown,"Verify heatsink thermal rating, fans and airflow; passive server coolers require chassis airflow"));
    }
    if let Some(psu) = first(Kind::Psu) {
        let loads: Vec<_> = parts
            .iter()
            .filter(|c| c.kind != Kind::Psu && c.kind != Kind::Case)
            .collect();
        let (known, complete) = power_load(parts);
        let required = (known * 125).div_ceil(100);
        let capacity = psu.specs.psu_w.map(u64::from);
        if !complete && capacity.is_some_and(|w| required > w) {
            out.push(finding(
                "psu.capacity_125_percent",
                Status::Incompatible,
                format!("Known loads alone require at least {required} W with headroom"),
            ));
        } else {
            limit(
                &mut out,
                "psu.capacity_125_percent",
                complete.then_some(required),
                capacity,
            );
        }

        let mut demand = std::collections::BTreeMap::new();
        let mut unknown = false;
        for load in loads {
            if let Some(connectors) = &load.specs.required_connectors {
                for connector in connectors {
                    *demand.entry(connector).or_insert(0usize) += 1;
                }
            } else {
                unknown = true;
            }
        }
        let mut shortages = Vec::new();
        if let Some(have) = &psu.specs.connectors {
            for (name, count) in &demand {
                let available = have.iter().filter(|c| c == name).count();
                if available < *count {
                    shortages.push(format!(
                        "{name} requires at least {count}, available {available}"
                    ));
                }
            }
        }
        out.push(if !shortages.is_empty() {
            finding("psu.connectors", Status::Incompatible, shortages.join(", "))
        } else if unknown || psu.specs.connectors.is_none() {
            finding(
                "psu.connectors",
                Status::Unknown,
                "Verify missing connector counts for all loads and the PSU",
            )
        } else {
            finding(
                "psu.connectors",
                Status::Compatible,
                format!("Combined connector demand {demand:?} fits PSU"),
            )
        });
        if let Some(case) = first(Kind::Case) {
            member(
                &mut out,
                "psu.form_factor",
                psu.specs.form_factor.as_deref(),
                case.specs.supported_form_factors.as_ref(),
            );
        }
        out.push(finding("psu.transients",Status::Unknown,"Verify combined connector counts, OEM pinouts, PSU condition and transient load headroom"));
    }
    for c in parts.iter().filter(|c| {
        matches!(
            c.kind,
            Kind::Cpu | Kind::Gpu | Kind::Motherboard | Kind::NetworkAdapter
        )
    }) {
        out.push(finding(
            "os.linux",
            match c.specs.linux_support {
                Some(true) => Status::Compatible,
                Some(false) => Status::Incompatible,
                None => Status::Unknown,
            },
            format!(
                "{}: verify Linux kernel/driver version support against intended OS",
                c.model
            ),
        ));
    }
    out.push(finding("assembly.essentials",Status::Unknown,"Verify boot media, firmware, network access, display/headless boot, cables, standoffs, fans and thermal compound; core parts alone do not establish a complete working machine"));
    out
}
pub fn aggregate(findings: &[Finding]) -> Status {
    if findings.iter().any(|f| f.status == Status::Incompatible) {
        Status::Incompatible
    } else if findings.iter().any(|f| f.status == Status::Unknown) {
        Status::Unknown
    } else if findings.iter().any(|f| f.status == Status::Conditional) {
        Status::Conditional
    } else {
        Status::Compatible
    }
}
