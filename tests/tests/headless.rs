//! The built runner, with no window: does it boot the European image and run?

use lb_tests::*;

const CYCLES: u64 = 60_000_000;

#[test]
fn boots_the_european_image_headless() {
    let Some(bin) = runner().or_else(|| skip("boots_the_european_image_headless", "no built runner (run port/build-macos.sh)")) else { return };
    let Some(rom) = eu_rom().or_else(|| skip("boots_the_european_image_headless", "no European ROM in build/rom")) else { return };
    assert_eq!(sha1_hex(&rom), EU_SHA1, "the ROM in build/rom is not the European image");

    let out = run_headless(&bin, &rom, CYCLES, "boot");
    let log = text(&out);
    assert!(out.status.success(), "runner exited with {:?}\n{log}", out.status);
    assert!(log.contains(EU_SHA1), "the runner did not report the European SHA-1\n{log}");
    assert!(
        log.contains("registered configured title banks"),
        "the recompiled title banks were not registered for this ROM\n{log}"
    );
    assert!(log.contains("dual-CPU from reset"), "the run did not start\n{log}");
    assert!(
        log.contains(&format!("cycles={}", CYCLES)) || log.contains("ARM9: PC="),
        "no final ARM9 state\n{log}"
    );
}

/// The simulation is deterministic (docs/25), so two identical runs must end
/// in the same ARM9 and ARM7 state. A difference means nondeterminism crept in
/// (a timing dependency, an uninitialised read), which would desync lockstep
/// multiplayer.
#[test]
fn two_runs_end_in_the_same_cpu_state() {
    let Some(bin) = runner().or_else(|| skip("two_runs_end_in_the_same_cpu_state", "no built runner")) else { return };
    let Some(rom) = eu_rom().or_else(|| skip("two_runs_end_in_the_same_cpu_state", "no European ROM")) else { return };

    let state = |tag: &str| -> (String, String) {
        let log = text(&run_headless(&bin, &rom, CYCLES, tag));
        let line = |prefix: &str| {
            log.lines()
                .find(|l| l.trim_start().starts_with(prefix))
                .unwrap_or_else(|| panic!("no '{prefix}' line in:\n{log}"))
                .trim()
                .to_string()
        };
        (line("ARM9: PC="), line("ARM7: PC="))
    };

    let a = state("det-a");
    let b = state("det-b");
    assert_eq!(a, b, "two identical headless runs ended in different CPU states");
}

/// A ROM that is not the European image must be refused, not run with banks
/// that were lifted from different code.
#[test]
fn the_us_image_is_not_booted_unconverted() {
    let Some(bin) = runner().or_else(|| skip("the_us_image_is_not_booted_unconverted", "no built runner")) else { return };
    let Some(us) = us_rom().or_else(|| skip("the_us_image_is_not_booted_unconverted", "set LB_ROM_US")) else { return };

    let log_out = run_headless(&bin, &us, 1_000_000, "us-raw");
    let log = text(&log_out);
    assert!(
        !log.contains("registered configured title banks"),
        "the recompiled banks were registered for a ROM they were not lifted from\n{log}"
    );
}
