//! The USA -> Europe conversion (tools/lb_us_to_eur.py).

use lb_tests::*;
use std::process::Command;

#[test]
fn a_usa_rom_converts_to_the_exact_european_image() {
    let t = "a_usa_rom_converts_to_the_exact_european_image";
    let Some(us) = us_rom().or_else(|| skip(t, "set LB_ROM_US to a USA .nds")) else { return };
    let Some(delta) = delta().or_else(|| skip(t, "set LB_DELTA to usa_to_eur.lbdelta (it ships in the release zip)")) else { return };

    let dir = scratch("convert");
    let out_rom = dir.join("eu.nds");
    let out = Command::new(python())
        .arg(repo_root().join("tools").join("lb_us_to_eur.py"))
        .arg(&us)
        .arg(&delta)
        .arg(&out_rom)
        .output()
        .expect("start python");
    let log = text(&out);
    assert!(out.status.success(), "conversion failed:\n{log}");
    assert_eq!(sha1_hex(&out_rom), EU_SHA1, "the converted image is not the European one\n{log}");
    // The input is only read.
    assert!(us.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_non_usa_rom_is_refused_and_nothing_is_written() {
    let t = "a_non_usa_rom_is_refused_and_nothing_is_written";
    let Some(eu) = eu_rom().or_else(|| skip(t, "no European ROM in build/rom")) else { return };
    let Some(delta) = delta().or_else(|| skip(t, "set LB_DELTA")) else { return };

    let dir = scratch("convert-refuse");
    let out_rom = dir.join("eu.nds");
    let out = Command::new(python())
        .arg(repo_root().join("tools").join("lb_us_to_eur.py"))
        .arg(&eu) // already European: game code C5SP, not C5SE
        .arg(&delta)
        .arg(&out_rom)
        .output()
        .expect("start python");
    assert!(!out.status.success(), "a European ROM was accepted as USA input");
    assert!(!out_rom.exists(), "an output file was written for a refused input");
    let _ = std::fs::remove_dir_all(&dir);
}
