//! Sets `RFP_BUILD` to the version followed by where the build came from, so a
//! binary is identifiable: `v0.1.0 - commit 0123456789` for the short hash of
//! the Git checkout's `HEAD`, or `v0.1.0 - flake rev 0123456` for the Nix
//! flake revision, which the Nix package passes as `RFP_FLAKE_REV` because its
//! source has no Git checkout. The version stands alone when neither is known.
//!
//! It also collects the license texts the Information dialog shows: the
//! application's own, those of the components in `licenses/`, and those of
//! every Rust crate in the locked dependency graph of this binary.
//!
//! Last, it generates the typed accessors of the translations in `locales/`,
//! one folder per language, which `src/i18n.rs` includes.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

type Error = Box<dyn std::error::Error>;

fn main() -> Result<(), Error> {
    println!("cargo::rerun-if-env-changed=RFP_FLAKE_REV");
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let origin = std::env::var("RFP_FLAKE_REV")
        .ok()
        .filter(|rev| !rev.is_empty())
        .map(|rev| format!("flake rev {rev}"))
        .or_else(|| git_commit().map(|commit| format!("commit {commit}")));
    let build = match origin {
        Some(origin) => format!("{version} - {origin}"),
        None => version,
    };
    println!("cargo::rustc-env=RFP_BUILD={build}");
    translations()?;
    licenses()
}

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// Reruns the build script when the named file below the Git directory changes.
/// A missing file would rerun it on every build, so only existing files count.
fn watch(name: &str) {
    let Some(path) = git(&["rev-parse", "--path-format=absolute", "--git-path", name]) else {
        return;
    };
    if PathBuf::from(&path).exists() {
        println!("cargo::rerun-if-changed={path}");
    }
}

fn git_commit() -> Option<String> {
    let commit = git(&["rev-parse", "--short=10", "HEAD"])?;
    // A checkout changes HEAD, a commit the branch ref, which may be packed.
    watch("HEAD");
    if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
        watch(&branch);
    }
    watch("packed-refs");
    Some(commit)
}

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
const NOTICE_REVIEWS: &str = "vendor/cargo-notices";

/// One entry of the license list: a name, a detail line and its notice files.
struct Entry {
    name: String,
    detail: String,
    notices: Vec<(String, PathBuf)>,
}

/// Writes `licenses-local.rs` with the repository's own license files and
/// `licenses-cargo.rs` with the crates' ones. Collecting the crates queries
/// Cargo, so that file is only rebuilt when the lockfile or target changes.
fn licenses() -> Result<(), Error> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    for path in [
        "Cargo.lock",
        "LICENSE.md",
        "licenses",
        "assets/fonts/LICENSE.txt",
        NOTICE_REVIEWS,
    ] {
        println!("cargo::rerun-if-changed={}", root.join(path).display());
    }

    let app = Entry {
        name: "RustyFunPlayer".into(),
        detail: env!("CARGO_PKG_LICENSE").into(),
        notices: vec![("LICENSE.md".into(), root.join("LICENSE.md"))],
    };
    let mut files = fs::read_dir(root.join("licenses"))?
        .map(|file| file.map(|file| file.path()))
        .collect::<Result<Vec<_>, _>>()?;
    files.push(root.join("assets/fonts/LICENSE.txt"));
    let mut bundled: Vec<Entry> = files
        .into_iter()
        .map(|path| {
            let file = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let name = if file == "LICENSE.txt" {
                "Roboto-Apache-2.0".to_owned()
            } else {
                file.rsplit_once('.')
                    .map_or(file.clone(), |(stem, _)| stem.to_owned())
            };
            Entry {
                name,
                detail: String::new(),
                notices: vec![(file, path)],
            }
        })
        .collect();
    bundled.sort_by_key(|entry| entry.name.to_lowercase());
    let mut local = String::new();
    write_entries(&mut local, "L", &[app], "APP")?;
    write_entries(&mut local, "B", &bundled, "BUNDLED")?;
    fs::write(out.join("licenses-local.rs"), local)?;

    let lock = fs::read(root.join("Cargo.lock"))?;
    let target = std::env::var("TARGET")?;
    let key = format!("{target}\n{:x}\n", fingerprint(&lock));
    let key_path = out.join("licenses-cargo.key");
    if fs::read_to_string(&key_path).is_ok_and(|cached| cached == key) {
        return Ok(());
    }
    let mut generated = String::new();
    match crate_entries(&root, &target) {
        Ok(crates) => {
            write_entries(&mut generated, "C", &crates, "CRATES")?;
            generated.push_str("const CRATES_ERROR: Option<&str> = None;\n");
        }
        Err(error) => {
            println!("cargo::warning=Rust crate licenses were not collected: {error}");
            write_entries(&mut generated, "C", &[], "CRATES")?;
            writeln!(
                generated,
                "const CRATES_ERROR: Option<&str> = Some({error:?});"
            )?;
        }
    }
    fs::write(out.join("licenses-cargo.rs"), generated)?;
    fs::write(key_path, key)?;
    Ok(())
}

/// FNV-1a, which only has to notice a changed lockfile.
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Writes the entries as a `&[Entry]` constant, each distinct text once.
fn write_entries(
    out: &mut String,
    prefix: &str,
    entries: &[Entry],
    name: &str,
) -> Result<(), Error> {
    let mut texts: HashMap<String, String> = HashMap::new();
    let mut items = String::new();
    for entry in entries {
        write!(
            items,
            "Entry {{ name: {:?}, detail: {:?}, notices: &[",
            entry.name, entry.detail
        )?;
        for (file, path) in &entry.notices {
            let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
            let text = match String::from_utf8(bytes) {
                Ok(text) => text.replace("\r\n", "\n"),
                Err(_) => {
                    "This file is not text. It is distributed alongside the application.".into()
                }
            };
            let count = texts.len();
            let constant = texts
                .entry(text)
                .or_insert_with(|| format!("{prefix}{count}"));
            write!(items, "Notice {{ file: {file:?}, text: {constant} }}, ")?;
        }
        items.push_str("] },\n");
    }
    let mut constants: Vec<_> = texts.into_iter().collect();
    constants.sort_by(|a, b| a.1.cmp(&b.1));
    for (text, constant) in constants {
        writeln!(out, "const {constant}: &str = {text:?};")?;
    }
    writeln!(out, "const {name}: &[Entry] = &[\n{items}];")?;
    Ok(())
}

fn cargo(root: &Path, args: &[&str]) -> Result<String, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let output = Command::new(cargo)
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("cargo {} failed: {}", args[0], stderr.trim()));
    }
    String::from_utf8(output.stdout).map_err(|error| error.to_string())
}

/// The crates the release binary links, as `tools/parity/cargo_notices.py`
/// selects them for the shipped notices, with the same license file rules.
fn crate_entries(root: &Path, target: &str) -> Result<Vec<Entry>, String> {
    let host = std::env::var("HOST").map_err(|error| error.to_string())?;
    let mut metadata_args = vec!["metadata", "--locked", "--offline", "--format-version", "1"];
    metadata_args.extend(["--filter-platform", target]);
    if host != target {
        metadata_args.extend(["--filter-platform", &host]);
    }
    let metadata: Value =
        serde_json::from_str(&cargo(root, &metadata_args)?).map_err(|error| error.to_string())?;
    // Metadata resolves features for the whole workspace, dev edges included,
    // so the tree states which packages this binary actually uses.
    let tree = cargo(
        root,
        &[
            "tree",
            "--locked",
            "--offline",
            "--package",
            "rfp-ui",
            "--target",
            target,
            "--edges",
            "normal,build",
            "--prefix",
            "none",
            "--format",
            "{p}",
            "--color",
            "never",
        ],
    )?;
    let workspace: Vec<&Value> = metadata["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let mut packages = HashMap::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let (Some(name), Some(version)) = (package["name"].as_str(), package["version"].as_str())
        else {
            continue;
        };
        let directory = Path::new(package["manifest_path"].as_str().unwrap_or_default())
            .parent()
            .unwrap_or(Path::new(""))
            .to_owned();
        let label = if package["source"].is_null() {
            format!("{name} v{version} ({})", directory.display())
        } else {
            format!("{name} v{version}")
        };
        packages.insert(label, (package, directory));
    }
    let reviews = notice_reviews(root)?;
    let mut entries = BTreeMap::new();
    for line in tree.lines().filter(|line| !line.is_empty()) {
        let label = line
            .trim_end_matches(" (*)")
            .trim_end_matches(" (proc-macro)");
        let (package, directory) = packages
            .get(label)
            .ok_or_else(|| format!("{label} is missing from the Cargo metadata"))?;
        if workspace.contains(&&package["id"]) {
            continue;
        }
        let name = package["name"].as_str().unwrap_or_default();
        let version = package["version"].as_str().unwrap_or_default();
        let mut notices = BTreeMap::new();
        source_notices(directory, directory, &mut notices)?;
        if let Some(declared) = package["license_file"].as_str() {
            let path = directory.join(declared);
            if path.is_file() && !declared.contains("..") {
                notices.insert(declared.replace('\\', "/"), path);
            }
        }
        if package["source"].as_str() == Some(CRATES_IO) {
            for (file, path) in reviews
                .get(&(name.to_owned(), version.to_owned()))
                .into_iter()
                .flatten()
            {
                notices.entry(file.clone()).or_insert_with(|| path.clone());
            }
        }
        let license = package["license"]
            .as_str()
            .unwrap_or("License not declared");
        entries.insert(
            (name.to_owned(), version.to_owned()),
            Entry {
                name: format!("{name} {version}"),
                detail: license.replace(" / ", " OR ").replace('/', " OR "),
                notices: notices.into_iter().collect(),
            },
        );
    }
    Ok(entries.into_values().collect())
}

/// The retained upstream notices of crates that publish none, by crate.
/// Notice files by crate name and version.
type Reviews = HashMap<(String, String), Vec<(String, PathBuf)>>;

fn notice_reviews(root: &Path) -> Result<Reviews, String> {
    let index = root.join(NOTICE_REVIEWS).join("index.json");
    let groups: Value =
        serde_json::from_slice(&fs::read(&index).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
    let mut reviews = HashMap::new();
    for (group_name, group) in groups.as_object().into_iter().flatten() {
        for krate in group["crates"].as_array().into_iter().flatten() {
            let revision = &krate["revision"];
            let files = group["files"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|file| !file["sources"][revision.as_str().unwrap_or_default()].is_null())
                .filter_map(|file| file["path"].as_str())
                .map(|path| {
                    (
                        path.to_owned(),
                        root.join(NOTICE_REVIEWS).join(group_name).join(path),
                    )
                })
                .collect();
            let key = (
                krate["name"].as_str().unwrap_or_default().to_owned(),
                krate["version"].as_str().unwrap_or_default().to_owned(),
            );
            reviews.insert(key, files);
        }
    }
    Ok(reviews)
}

fn source_notices(
    root: &Path,
    directory: &Path,
    notices: &mut BTreeMap<String, PathBuf>,
) -> Result<(), String> {
    let entries =
        fs::read_dir(directory).map_err(|error| format!("{}: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        let path = entry.path();
        if kind.is_dir() {
            if !name.starts_with('.') {
                source_notices(root, &path, notices)?;
            }
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let in_licenses = relative.parent().is_some_and(|parent| {
            parent
                .iter()
                .any(|part| part.eq_ignore_ascii_case("licenses"))
        });
        if (in_licenses || license_name(&name) || notice_name(&name)) && path.is_file() {
            notices.insert(relative.to_string_lossy().replace('\\', "/"), path);
        }
    }
    Ok(())
}

fn separated(rest: &str, separators: &[char]) -> bool {
    rest.is_empty() || rest.starts_with(separators)
}

fn license_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let prefixed = ["license", "licence", "copying", "unlicense"]
        .iter()
        .any(|word| {
            lower
                .strip_prefix(word)
                .is_some_and(|rest| separated(rest, &['.', '_', ' ', '-']))
        });
    let suffixed = ["", ".txt", ".md", ".rst"].iter().any(|extension| {
        lower.strip_suffix(extension).is_some_and(|stem| {
            ["license", "licence"].iter().any(|word| {
                stem.strip_suffix(word)
                    .is_some_and(|before| before.ends_with(['-', '_', '.', ' ']))
            })
        })
    });
    prefixed || suffixed
}

fn notice_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let rest = if let Some(rest) = lower.strip_prefix("copyright") {
        rest
    } else {
        let separator = ['-', '_', '.', ' '];
        let notice = match lower.strip_prefix("third") {
            Some(rest) => {
                let rest = rest.strip_prefix(separator).unwrap_or(rest);
                let Some(rest) = rest.strip_prefix("party") else {
                    return false;
                };
                rest.strip_prefix(separator).unwrap_or(rest)
            }
            None => &lower,
        };
        let Some(rest) = notice.strip_prefix("notice") else {
            return false;
        };
        rest.strip_prefix('s').unwrap_or(rest)
    };
    separated(rest, &['_', ' ', '-'])
        || rest.strip_prefix('.').is_some_and(|extension| {
            ["txt", "md", "rst", "rtf", "html", "pdf", "adoc"].contains(&extension)
        })
}

/// Writes `l10n.rs`, a typed accessor for every message in `locales/`, and
/// the joined `translations.ftl` it embeds. Each message must exist in every
/// language with the same variables; one that does not gets no accessor, so
/// using it fails to compile.
fn translations() -> Result<(), Error> {
    let out = std::env::var("OUT_DIR")?;
    let ftl = fluent_typed::FtlOutputOptions::single_file(&format!("{out}/translations.ftl"));
    let options = fluent_typed::BuildOptions::default()
        .with_locales_folder("locales")
        .with_output_file_path(&format!("{out}/l10n.rs"))
        .with_ftl_output(ftl)
        .with_lint_level(fluent_typed::LintLevel::Deny)
        // The interface has no right-to-left language yet, and the bundled
        // font has no glyphs for the isolation marks.
        .without_bidi_isolation()
        .without_format();
    fluent_typed::try_build_from_locales_folder(options)?;
    Ok(())
}
