//! Static catalogue. No browser session, private workspace or online dependencies.
use crate::{
    model::Config,
    store::{self, PublicBuild},
};
use anyhow::{Context, Result, ensure};
use askama::Template;
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};

struct Entry {
    file: String,
    build: PublicBuild,
}
#[derive(Template)]
#[template(path = "catalogue.html")]
struct Page<'a> {
    webfont: bool,
    title: String,
    description: String,
    canonical: Option<String>,
    image: Option<String>,
    name: &'a str,
    tagline: &'a str,
    organization: &'a str,
    organization_url: Option<&'a str>,
    footer: &'a str,
    handle: &'a str,
    entries: &'a [Entry],
    current: Option<&'a Entry>,
    units: usize,
}

fn summary(build: &PublicBuild) -> String {
    let mut text = format!(
        "{} · {} {}. ",
        build.stage,
        build.parts.len(),
        if build.parts.len() == 1 {
            "part"
        } else {
            "parts"
        }
    );
    let mut labels = Vec::new();
    for kind in ["Motherboard", "CPU", "GPU", "Switch", "Memory"] {
        if let Some((_, label)) = build.parts.iter().find(|(category, _)| category == kind) {
            let qty = build
                .parts
                .iter()
                .filter(|(category, model)| category == kind && model == label)
                .count();
            let part = if qty > 1 {
                format!("{qty} × {label}")
            } else {
                label.clone()
            };
            if labels.join(", ").chars().count() + part.chars().count() <= 85 {
                labels.push(part);
            }
        }
    }
    let description = build
        .description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let condensed = !labels.is_empty() && description.chars().count() + text.chars().count() > 160;
    if condensed {
        text.push_str(&labels.join(", "));
        text.push_str(". ");
    }
    for sentence in description.split_inclusive(". ") {
        if text.chars().count() + sentence.chars().count() > 160 {
            break;
        }
        text.push_str(sentence);
        if condensed {
            break;
        }
    }
    if text.trim_end().chars().count() < 40 {
        for (category, model) in &build.parts {
            let part = format!("{category} / {model}. ");
            if text.chars().count() + part.chars().count() > 160 {
                break;
            }
            text.push_str(&part);
        }
    }
    text.trim().to_owned()
}

const MARKER: &str = ".scrapyard-export";
fn manifest(dir: &Path) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(dir)? {
        let item = entry?;
        ensure!(
            item.file_type()?.is_file(),
            "Refusing nested directories or links in output"
        );
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("Invalid output filename"))?;
        if name != MARKER {
            let bytes = fs::read(item.path())?;
            files.insert(name, format!("{:x}", Sha256::digest(bytes)));
        }
    }
    Ok(files)
}

fn install(stage: tempfile::TempDir, out: &Path) -> Result<()> {
    let dir = stage.path().join("catalogue");
    fs::write(dir.join(MARKER), serde_json::to_vec(&manifest(&dir)?)?)?;
    if out.try_exists()? {
        ensure!(
            out.symlink_metadata()?.is_dir(),
            "Output must be a real directory"
        );
        if fs::read_dir(out)?.next().is_some() {
            let existing = manifest(out)?;
            ensure!(
                fs::read(out.join(MARKER))
                    .context("Choose an empty directory or a previous Scrapyard export")?
                    == serde_json::to_vec(&existing)?,
                "Output has changed. Choose a new directory."
            );
        }
        let backup = stage.path().join("previous");
        fs::rename(out, &backup)?;
        if let Err(e) = fs::rename(&dir, out) {
            if fs::rename(&backup, out).is_err() {
                anyhow::bail!(
                    "Could not restore previous export. Preserved at {}",
                    stage.keep().display()
                )
            }
            return Err(e.into());
        }
    } else {
        fs::rename(dir, out)?
    }
    Ok(())
}

pub fn catalogue(cfg: &Config, user: &str, out: &Path) -> Result<()> {
    let mut db = Connection::open_with_flags(&cfg.database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    ensure!(
        tx.query_row("PRAGMA application_id", [], |r| r.get::<_, i64>(0))? == 1396920882,
        "Expected Scrapyard accounts database"
    );
    let handle: String = tx
        .query_row("SELECT username FROM users WHERE username=?", [user], |r| {
            r.get(0)
        })
        .context("Unknown account")?;
    let mut entries = Vec::new();
    let mut stmt=tx.prepare("SELECT b.id,b.share FROM builds b JOIN users u ON u.id=b.owner WHERE u.username=? AND b.share IS NOT NULL ORDER BY b.name COLLATE NOCASE,b.id")?;
    for row in stmt.query_map([&handle], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })? {
        let (id, token) = row?;
        let build = store::shared(&tx, &token)?.context("Missing public build")?;
        let slug = build
            .name
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let hash = format!("{:x}", Sha256::digest(id.as_bytes()));
        entries.push(Entry {
            file: format!("build-{slug}-{}.html", &hash[..12]),
            build,
        });
    }
    let units = entries.iter().map(|e| e.build.parts.len()).sum();
    let mut page = Page {
        title: format!("{} — Reclaimed Hardware Catalogue", cfg.name),
        description: format!(
            "{} Explore {} builds and {} reclaimed parts from @{}, with hardware lists and assembly status for each machine.",
            cfg.tagline,
            entries.len(),
            units,
            handle
        ),
        canonical: cfg.catalogue_url.clone(),
        image: cfg
            .catalogue_url
            .as_ref()
            .filter(|_| cfg.catalogue_image.is_some())
            .map(|base| format!("{base}preview.png")),
        webfont: cfg.display_font.is_some(),
        name: &cfg.name,
        tagline: &cfg.tagline,
        organization: &cfg.organization,
        organization_url: cfg.organization_url.as_deref(),
        footer: &cfg.footer,
        handle: &handle,
        entries: &entries,
        current: None,
        units,
    };
    let parent = out.parent().context("Choose an output directory")?;
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    fs::create_dir_all(parent)?;
    let stage = tempfile::tempdir_in(parent)?;
    let dir = stage.path().join("catalogue");
    fs::create_dir(&dir)?;
    fs::write(dir.join("index.html"), page.render()?)?;
    for entry in &entries {
        page.current = Some(entry);
        page.title = format!("{} — {} | {}", entry.build.name, cfg.name, cfg.organization);
        page.description = summary(&entry.build);
        page.canonical = cfg
            .catalogue_url
            .as_ref()
            .map(|base| format!("{base}{}", entry.file));
        fs::write(dir.join(&entry.file), page.render()?)?;
    }
    if let Some(path) = &cfg.catalogue_image {
        let png = fs::read(path).context("Read catalogue preview")?;
        ensure!(
            png.starts_with(b"\x89PNG\r\n\x1a\n")
                && png.get(16..20) == Some(1200_u32.to_be_bytes().as_slice())
                && png.get(20..24) == Some(630_u32.to_be_bytes().as_slice()),
            "Expected a 1200 by 630 PNG preview"
        );
        fs::write(dir.join("preview.png"), png)?;
    }
    let mut css = include_str!("../static/style.css")
        .replace("url(/static/", "url(")
        .replace("url(/favicon.ico)", "url(mark.svg)");
    if let Some(path) = &cfg.display_font {
        let bytes = fs::read(path).context("Read display webfont")?;
        ensure!(bytes.starts_with(b"wOF2"), "Expected a WOFF2 display font");
        fs::write(dir.join("display.woff2"), bytes)?;
    } else {
        css = css.replace(",url(display.woff2) format(\"woff2\")", "");
    }
    fs::write(
        dir.join("style.css"),
        css + include_str!("../static/catalogue.css"),
    )?;
    for (file, data) in [
        ("rack.svg", include_bytes!("../static/rack.svg").as_slice()),
        ("mark.svg", include_bytes!("../static/mark.svg").as_slice()),
        (
            "plex.woff2",
            include_bytes!("../static/fonts/ibm-plex-mono-latin-400.woff2").as_slice(),
        ),
        (
            "plex-semibold.woff2",
            include_bytes!("../static/fonts/ibm-plex-mono-latin-600.woff2").as_slice(),
        ),
        (
            "OFL.txt",
            include_bytes!("../static/fonts/OFL.txt").as_slice(),
        ),
        (".nojekyll", b"".as_slice()),
    ] {
        fs::write(dir.join(file), data)?;
    }
    install(stage, out)?;
    println!(
        "@{handle} / {} builds / {} parts / {}",
        entries.len(),
        page.units,
        out.display()
    );
    Ok(())
}
