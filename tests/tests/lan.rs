//! The local-wireless UDP transport that carries multiplayer, headless.
//!
//! This proves the sockets come up and that concurrent instances do not collide.
//! It does NOT prove frames cross between instances or that a match works: that
//! needs the game's own menus (live test, later).

use lb_tests::*;
use std::process::{Command, Stdio};

const BASE_PORT: u32 = 26710;

fn spawn(bin: &std::path::Path, rom: &std::path::Path, tag: &str) -> (std::process::Child, std::path::PathBuf) {
    let dir = scratch(tag);
    let child = Command::new(bin)
        .current_dir(&dir)
        .env("NDS_3D_RENDERER", "soft")
        .arg("dummy")
        .arg("150000000")
        .arg("--rom")
        .arg(rom)
        .arg("--config")
        .arg(repo_root().join("port").join("game.toml"))
        .args(["--boot", "direct"])
        .arg("--save-path")
        .arg(dir.join("t.sav"))
        .args(["--generated-firmware", "--network", "off", "--local-wireless", "on", "--freebios", "--rtc-host"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the runner");
    (child, dir)
}

#[test]
fn two_instances_get_distinct_indexes_and_ports() {
    let t = "two_instances_get_distinct_indexes_and_ports";
    let Some(bin) = runner().or_else(|| skip(t, "no built runner")) else { return };
    let Some(rom) = eu_rom().or_else(|| skip(t, "no European ROM in build/rom")) else { return };

    // Start both before either finishes, so the claim has to resolve a clash.
    let (a, da) = spawn(&bin, &rom, "lan-a");
    let (b, db) = spawn(&bin, &rom, "lan-b");
    let oa = a.wait_with_output().expect("wait a");
    let ob = b.wait_with_output().expect("wait b");
    let (la, lb) = (text(&oa), text(&ob));
    let _ = std::fs::remove_dir_all(da);
    let _ = std::fs::remove_dir_all(db);

    for (name, o, log) in [("a", &oa, &la), ("b", &ob, &lb)] {
        assert!(o.status.success(), "instance {name} failed: {:?}\n{log}", o.status);
        assert!(
            !log.contains("Windows-only"),
            "instance {name}: the UDP transport is not built for this platform\n{log}"
        );
    }

    let enabled = |log: &str| -> (u32, u32) {
        let line = log
            .lines()
            .find(|l| l.contains("[local_mp] enabled instance="))
            .unwrap_or_else(|| panic!("no 'enabled' line (socket never bound):\n{log}"));
        let num = |key: &str| -> u32 {
            let at = line.find(key).expect(key) + key.len();
            line[at..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap()
        };
        (num("instance="), num("port="))
    };
    let (ia, pa) = enabled(&la);
    let (ib, pb) = enabled(&lb);
    assert_ne!(ia, ib, "both instances claimed index {ia}");
    assert_ne!(pa, pb, "both instances bound UDP port {pa}");
    assert_eq!(pa, BASE_PORT + ia, "port is not base + index");
    assert_eq!(pb, BASE_PORT + ib, "port is not base + index");
}
