//! Shared helpers for the headless tests.
//!
//! Nothing here needs a window. The tests drive the *built* runner in its batch
//! mode (no `--interactive`) and the Python tools, and they only use files the
//! player already has. A test whose inputs are missing prints `SKIPPED` and
//! passes, unless `LB_REQUIRE=1`, which turns every skip into a failure (use it
//! on a machine that is supposed to have everything).
//!
//! Environment (all optional):
//!   LB_BIN       the runner (default: ../build/LegoBattles, .exe on Windows)
//!   LB_ROM_EU    the European image (default: the .nds in ../build/rom/)
//!   LB_ROM_US    a USA ROM, for the conversion test
//!   LB_DELTA     usa_to_eur.lbdelta, for the conversion test
//!   LB_PYTHON    the Python to run the tools with

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub const EU_SHA1: &str = "da60469bd143eb8f47ecf0d7951181b4783c91b4";
pub const US_SHA1: &str = "f25d090feb840e9b4b07546b6929d897e3fb3965";

/// The repository root (this crate lives in `<root>/tests`).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("tests/ has a parent")
        .to_path_buf()
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.exists())
}

/// Skip (or fail, with LB_REQUIRE=1) and return `None`.
pub fn skip<T>(test: &str, why: &str) -> Option<T> {
    if std::env::var("LB_REQUIRE").map(|v| v == "1").unwrap_or(false) {
        panic!("{test}: required input missing: {why}");
    }
    eprintln!("SKIPPED {test}: {why}");
    None
}

/// Slow tests (about a minute and a half each) run only with LB_SLOW=1.
pub fn slow_enabled(test: &str) -> bool {
    if std::env::var("LB_SLOW").map(|v| v == "1").unwrap_or(false) {
        return true;
    }
    // Not routed through skip(): LB_REQUIRE means "inputs must exist", and a
    // slow test that was simply not asked for is not a missing input.
    eprintln!("SKIPPED {test}: slow test; set LB_SLOW=1 to run it");
    false
}

pub fn runner() -> Option<PathBuf> {
    let name = if cfg!(windows) { "LegoBattles.exe" } else { "LegoBattles" };
    let p = env_path("LB_BIN").unwrap_or_else(|| repo_root().join("build").join(name));
    p.exists().then_some(p)
}

pub fn eu_rom() -> Option<PathBuf> {
    if let Some(p) = env_path("LB_ROM_EU") {
        return Some(p);
    }
    let dir = repo_root().join("build").join("rom");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().map(|x| x.eq_ignore_ascii_case("nds")).unwrap_or(false))
}

pub fn us_rom() -> Option<PathBuf> {
    env_path("LB_ROM_US")
}

pub fn delta() -> Option<PathBuf> {
    if let Some(p) = env_path("LB_DELTA") {
        return Some(p);
    }
    let p = repo_root().join(".macos-build-deps").join("usa_to_eur.lbdelta");
    p.exists().then_some(p)
}

pub fn python() -> String {
    std::env::var("LB_PYTHON")
        .unwrap_or_else(|_| if cfg!(windows) { "python".into() } else { "python3".into() })
}

pub fn sha1_hex(path: &Path) -> String {
    use sha1::{Digest, Sha1};
    let data = std::fs::read(path).expect("read file to hash");
    let mut h = Sha1::new();
    h.update(&data);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// A fresh scratch directory (the runner writes saves, identity and coverage
/// files into its working directory).
pub fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lb-tests-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Run the runner headless for `cycles` ARM9 cycles on `rom` and return its
/// output. Same flags as build/play.sh, minus `--interactive`.
pub fn run_headless(bin: &Path, rom: &Path, cycles: u64, tag: &str) -> Output {
    let dir = scratch(tag);
    let game_toml = repo_root().join("port").join("game.toml");
    let out = Command::new(bin)
        .current_dir(&dir)
        .env("NDS_3D_RENDERER", "soft")
        .arg("dummy")
        .arg(cycles.to_string())
        .arg("--rom")
        .arg(rom)
        .arg("--config")
        .arg(&game_toml)
        .args(["--boot", "direct"])
        .arg("--save-path")
        .arg(dir.join("t.sav"))
        .args([
            "--generated-firmware",
            "--network",
            "off",
            "--local-wireless",
            "off",
            "--freebios",
            "--rtc-host",
        ])
        .output()
        .expect("start the runner");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

/// stdout and stderr together, as text.
pub fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}
