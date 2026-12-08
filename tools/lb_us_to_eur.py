"""Turn a USA LEGO Battles ROM into the European image the port boots (macOS/Linux).

    python3 tools/lb_us_to_eur.py US.nds usa_to_eur.lbdelta OUT.nds

This is the same conversion the Windows first-run setup does (lb_setup.cpp,
docs/394, docs/395), using the same conversion file and the same algorithm
(tools/lb_region_delta.py convert()). The recompiled code is registered for
the European SHA-1 alone, so the port always runs the European image; the two
releases share every game file byte for byte (docs/04).

The gate is the OUTPUT: the result must have the European SHA-1, or nothing is
written. The input is only read. Unlike the Windows setup this does not insist
that the INPUT is a byte-exact retail dump: a dump with a different header
(for example a flash-cart release) converts fine as long as its code modules
are the retail ones, and the output hash proves it did.

The conversion file (data/usa_to_eur.lbdelta) is made from both dumps and is
therefore not in git; it ships inside the Windows release zip.
"""

import hashlib
import os
import sys
import types

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

# lb_region_delta imports bsdiff4 at module level, but only its *builder*
# uses it. The conversion (convert) does not, so a stub keeps this tool
# dependency-free.
try:
    import bsdiff4  # noqa: F401
except ImportError:
    sys.modules["bsdiff4"] = types.ModuleType("bsdiff4")

import lb_region_delta as d  # noqa: E402


def main():
    if len(sys.argv) != 4:
        print(__doc__)
        return 2
    src, delta, out = sys.argv[1:4]
    us = open(src, "rb").read()
    blob = open(delta, "rb").read()
    if blob[:8] != b"LBDELTA2":
        print("error: %s is not a LBDELTA2 conversion file" % delta, file=sys.stderr)
        return 1
    if blob[8:28].hex() != d.US_SHA1 or blob[28:48].hex() != d.EU_SHA1:
        print("error: the conversion file is not USA -> Europe", file=sys.stderr)
        return 1
    if us[12:16] != b"C5SE":
        print("error: %s is not a USA LEGO Battles ROM (game code %r)" % (src, us[12:16]), file=sys.stderr)
        return 1
    if len(us) != 0x8000000:
        print("error: expected a 128 MiB ROM, got %d bytes" % len(us), file=sys.stderr)
        return 1
    sha = hashlib.sha1(us).hexdigest()
    if sha != d.US_SHA1:
        print("note: input SHA-1 %s is not the retail USA dump (%s);" % (sha, d.US_SHA1))
        print("      the output hash below decides whether it still converts.")
    try:
        img = d.convert(us, blob)
    except Exception as e:  # a damaged or mismatched module table
        print("error: conversion failed (%s: %s)" % (type(e).__name__, e), file=sys.stderr)
        return 1
    got = hashlib.sha1(img).hexdigest()
    if got != d.EU_SHA1:
        print("error: conversion produced SHA-1 %s, not the European image %s" % (got, d.EU_SHA1), file=sys.stderr)
        return 1
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    tmp = out + ".part"
    with open(tmp, "wb") as f:
        f.write(img)
    os.replace(tmp, out)
    print("wrote %s (SHA-1 %s)" % (out, got))
    return 0


if __name__ == "__main__":
    sys.exit(main())
