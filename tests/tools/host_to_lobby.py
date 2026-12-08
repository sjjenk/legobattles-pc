"""Drive a running --interactive runner to Multiplayer > Host, through the game's own menus.

    python host_to_lobby.py <repo>/tools [debug_port]

Used by tests/tests/lan.rs. The runner must be up with SDL_VIDEODRIVER=dummy.
Taps are the repo's own: tools/lb_play.py ROUTE (title, profile, name) and
tools/lb_exp.py MP_ROUTE (Multiplayer), with the host's map/rules/army steps
from tools/lb_mp.py. Waits are fixed (the repo's harness comments explain why a
route like this is fragile); the test that calls this checks the OUTCOME, not
that every tap landed.
"""
import sys
import time

sys.path.insert(0, sys.argv[1])
from dbg import Dbg  # noqa: E402

port = int(sys.argv[2]) if len(sys.argv) > 2 else 19842

d = None
for _ in range(90):
    try:
        d = Dbg(port=port)
        break
    except Exception:
        time.sleep(1)
if d is None:
    print("no debug server on %d" % port)
    sys.exit(2)


def tap(x, y, hold=0.15):
    d.cmd("touch", x=x, y=y, down=True)
    time.sleep(hold)
    d.cmd("touch", x=x, y=y, down=False)


ROUTE = [
    ("boot", None, None, 25.0),
    ("title: touch to start", 128, 96, 3.0),
    ("profile: Create", 222, 179, 3.0),
    ("name: Q", 20, 70, 1.0),
    ("name: W", 44, 70, 1.0),
    ("name: E", 68, 70, 1.0),
    ("name: Ok", 213, 175, 4.0),
    ("menu: select Multiplayer", 171, 52, 3.0),
    ("menu: enter Multiplayer", 171, 52, 4.0),
    ("multiplayer: select Host", 72, 84, 3.0),
    ("multiplayer: enter Host", 72, 84, 4.0),
    ("map: Continue", 205, 169, 4.0),
    ("rules: Continue", 205, 169, 4.5),
    ("army: Continue", 205, 169, 5.0),
    ("opponent: Continue", 205, 169, 6.0),
]
for label, x, y, wait in ROUTE:
    if x is not None:
        tap(x, y)
    time.sleep(wait)
    print("  %s" % label, flush=True)
print("host should now be in its lobby", flush=True)
