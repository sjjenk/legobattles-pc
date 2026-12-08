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

/// A listening host learns several remote machines, not just the first.
///
/// This drives a real runner (headless SDL) through the game's own menus to
/// Multiplayer > Host, then plays the part of four other machines: four UDP
/// sockets with different source addresses send the transport's own hello
/// datagram. The host must log all four. That is the network half of "3
/// machines can play" (host + 2 clients need only 2; the extra headroom is the
/// transport's cap). It does NOT prove a match runs: that needs real clients.
///
/// Slow (about 2 minutes). Run with LB_SLOW=1.
#[test]
fn a_listening_host_learns_several_remote_machines() {
    use std::io::{BufRead, BufReader};
    use std::net::UdpSocket;

    let t = "a_listening_host_learns_several_remote_machines";
    if !slow_enabled(t) {
        return;
    }
    let Some(bin) = runner().or_else(|| skip(t, "no built runner")) else { return };
    let Some(rom) = eu_rom().or_else(|| skip(t, "no European ROM in build/rom")) else { return };

    let dir = scratch("lan-host");
    let log_path = dir.join("host.log");
    let log = std::fs::File::create(&log_path).expect("log file");
    let log2 = log.try_clone().expect("clone log");
    let mut host = Command::new(&bin)
        .current_dir(&dir)
        .env("NDS_3D_RENDERER", "soft")
        .env("SDL_VIDEODRIVER", "dummy")
        .env("SDL_AUDIODRIVER", "dummy")
        .env("LB_MP_LISTEN", "1")
        .arg("dummy")
        .arg("4000000000")
        .arg("--rom")
        .arg(&rom)
        .arg("--config")
        .arg(repo_root().join("port").join("game.toml"))
        .args(["--boot", "direct"])
        .arg("--save-path")
        .arg(dir.join("t.sav"))
        .args(["--interactive", "--generated-firmware", "--network", "off"])
        .args(["--local-wireless", "on", "--freebios", "--rtc-host"])
        // Its own index and port range, so it cannot share 26710.. with the
        // other LAN test when cargo runs them in parallel.
        .args(["--instance-index", "0", "--local-wireless-port", "27900"])
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log2))
        .spawn()
        .expect("start the host");

    // The game's own menus, driven through the runner's debug server by the
    // repo's tool (tools/dbg.py): title -> profile -> Multiplayer -> Host ->
    // map, rules, army, opponent.
    let script = repo_root().join("tests").join("tools").join("host_to_lobby.py");
    let driven = Command::new(python())
        .arg(&script)
        .arg(repo_root().join("tools"))
        .output()
        .expect("start the driver");
    let drive_log = text(&driven);

    // Four "machines": distinct source ports, same hello the transport sends.
    const MAGIC: u32 = 0x4946_494E;
    const HELLO: u32 = 0x4C42_484F;
    let socks: Vec<UdpSocket> = (0..4)
        .map(|i| UdpSocket::bind(("127.0.0.1", 40_101 + i as u16)).expect("bind a fake machine"))
        .collect();
    let mut dgram = Vec::new();
    for v in [MAGIC, 0u32, HELLO, 0u32] {
        dgram.extend_from_slice(&v.to_le_bytes());
    }
    dgram.extend_from_slice(&0u64.to_le_bytes());
    for _ in 0..40 {
        for s in &socks {
            let _ = s.send_to(&dgram, ("127.0.0.1", 27_900));
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
    // The send side: every machine the host learned must be sent to, not only
    // the first. Count the host's datagrams (same magic) at each socket.
    let mut heard = Vec::new();
    for s in &socks {
        s.set_read_timeout(Some(std::time::Duration::from_millis(50))).unwrap();
        let mut n = 0u32;
        let mut buf = [0u8; 2048];
        while let Ok(got) = s.recv(&mut buf) {
            if got >= 24 && u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) == MAGIC {
                n += 1;
            }
        }
        heard.push(n);
    }
    let _ = host.kill();
    let _ = host.wait();

    let lines: Vec<String> = BufReader::new(std::fs::File::open(&log_path).unwrap())
        .lines()
        .map_while(Result::ok)
        .collect();
    let learned: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains("peer learned"))
        .collect();
    let tail: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains("local_mp") || l.contains("lb_net") || l.contains("lb_vwh"))
        .rev()
        .take(25)
        .collect();
    let _ = std::fs::remove_dir_all(&dir);

    for (i, n) in heard.iter().enumerate() {
        assert!(
            *n > 0,
            "the host learned machine {i} but sent it nothing (datagrams heard per machine: {heard:?})"
        );
    }
    for port in 40_101..40_105 {
        assert!(
            learned.iter().any(|l| l.contains(&format!("127.0.0.1:{port}"))),
            "the host never learned the machine at port {port}\n--- driver ---\n{drive_log}\n--- learned ---\n{learned:#?}\n--- host log (last relevant lines) ---\n{tail:#?}"
        );
    }
}

/// The host-level wireless link's bytes, checked against what they have always
/// been.
///
/// A lobby can now be asked to seat four consoles (Multiplayer > Lobby size),
/// which makes the console count part of the link's layout: the dataset header,
/// how many blocks ride, the accept's trailing byte. What must NEVER change is
/// what a THREE-console session puts on the wire, because every build that has
/// ever spoken this protocol reads exactly that. The checks live in lb_vwh.cpp,
/// where the datagrams are built, and compare them with goldens written out by
/// hand from the layout that predates the change; they also check that a
/// four-console datagram differs in only the two places it may, and that a
/// reader laid out for three is never handed an item laid out for four.
///
/// This test only turns the checks on (LB_VWH_SELFTEST=1), runs the runner long
/// enough for its first frame, and fails when the verdict is not PASS.
#[test]
fn three_console_wire_bytes_are_unchanged() {
    let t = "three_console_wire_bytes_are_unchanged";
    let Some(bin) = runner().or_else(|| skip(t, "no built runner")) else { return };
    let Some(rom) = eu_rom().or_else(|| skip(t, "no European ROM in build/rom")) else { return };

    let dir = scratch("lan-wire-selftest");
    let out = Command::new(&bin)
        .current_dir(&dir)
        .env("NDS_3D_RENDERER", "soft")
        .env("SDL_VIDEODRIVER", "dummy")
        .env("SDL_AUDIODRIVER", "dummy")
        .env("LB_VWH_SELFTEST", "1")
        .arg("dummy")
        // Enough cycles to reach the first vblank, which is where the checks
        // run; the runner exits on its own at the end of them.
        .arg("60000000")
        .arg("--rom")
        .arg(&rom)
        .arg("--config")
        .arg(repo_root().join("port").join("game.toml"))
        .args(["--boot", "direct"])
        .arg("--save-path")
        .arg(dir.join("t.sav"))
        .args([
            "--generated-firmware",
            "--network",
            "off",
            "--local-wireless",
            "on",
            "--freebios",
            "--rtc-host",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the runner")
        .wait_with_output()
        .expect("wait for the runner");
    let _ = std::fs::remove_dir_all(&dir);

    let log = text(&out);
    let said: Vec<&str> = log.lines().filter(|l| l.contains("selftest")).collect();
    let failed: Vec<&&str> = said.iter().filter(|l| l.contains("FAIL")).collect();
    assert!(
        said.iter().any(|l| l.contains("selftest: PASS")),
        "no passing wire self-test: LB_VWH_SELFTEST never reached lb_vwh.cpp, \
         or a byte moved\n--- selftest lines ---\n{said:#?}\n--- log tail ---\n{}",
        log.lines().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")
    );
    assert!(
        failed.is_empty(),
        "the wire self-test reported a failure: {failed:#?}\n--- selftest lines ---\n{said:#?}"
    );
}

