#!/usr/bin/env python3
"""Make the local-wireless UDP transport build and run on macOS and Linux.

    python3 port/runner/posix_sockets.py <assembled>/runner/src/wifi_net.cpp

WHY. ndsrecomp's LocalMpTransport (the DS-wireless-over-UDP bridge that carries
local multiplayer, including between machines) is written against Winsock and
fenced with `#ifdef _WIN32`. On any other platform Begin() only logs "localhost
UDP transport is currently Windows-only" and every send and receive is a no-op,
so a macOS or Linux build runs the game but cannot play multiplayer at all.

WHAT. Inside the LocalMpTransport class only, the Windows fences also admit
LB_POSIX_SOCKETS, and a small shim supplies the Winsock names it uses (SOCKET,
closesocket, WSAGetLastError, ...) on top of BSD sockets. Windows builds are
unaffected: the shim is under `#ifndef _WIN32`, and this script is not run for
them.

Same discipline as apply_hooks.py: every anchor must appear EXACTLY once, and a
miss is a hard error, because a transform that silently misses would build
fine and just never connect.

Idempotent: a file that already carries LB_POSIX_SOCKETS is left alone.
"""

import re
import sys

SHIM = r'''
/* LB_POSIX_SOCKETS (port/runner/posix_sockets.py): the Winsock names the
   local-wireless transport uses, over BSD sockets. */
#ifndef _WIN32
#define LB_POSIX_SOCKETS 1
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <sys/file.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>
typedef int SOCKET;
#define INVALID_SOCKET (-1)
#define SOCKET_ERROR (-1)
#define closesocket close
#define WSAGetLastError() (errno)
#define WSAEWOULDBLOCK EWOULDBLOCK
#define WSAECONNRESET ECONNRESET
static inline int lb_set_nonblocking(SOCKET s) {
    const int f = fcntl(s, F_GETFL, 0);
    return f < 0 ? SOCKET_ERROR : fcntl(s, F_SETFL, f | O_NONBLOCK);
}
#endif
'''

CLAIM_OLD = '''        return i;   /* held, never closed */
    }
#endif
    return 0u;
}'''

CLAIM_NEW = '''        return i;   /* held, never closed */
    }
#else
    /* LB_POSIX_SOCKETS: an advisory lock per index, held for the life of the
       process; the OS drops it however the process ends. */
    for (uint32_t i = 0; i < 16u; ++i) {
        char name[96];
        std::snprintf(name, sizeof(name),
                      "/tmp/ndsrecomp-local-wireless-instance-%u.lock",
                      static_cast<unsigned>(i));
        const int fd = ::open(name, O_CREAT | O_RDWR, 0666);
        if (fd < 0) continue;
        if (::flock(fd, LOCK_EX | LOCK_NB) == 0) return i;   /* held, never closed */
        ::close(fd);
    }
#endif
    return 0u;
}'''


def die(msg):
    print("posix_sockets: " + msg, file=sys.stderr)
    sys.exit(1)


def once(text, old, new, what):
    n = text.count(old)
    if n != 1:
        die("anchor for '%s' found %d times (expected exactly 1)" % (what, n))
    return text.replace(old, new, 1)


def main():
    if len(sys.argv) != 2:
        die("usage: posix_sockets.py <wifi_net.cpp>")
    path = sys.argv[1]
    s = open(path, encoding="utf-8", newline="").read()
    if "LB_POSIX_SOCKETS" in s:
        print("  wifi_net.cpp already carries the POSIX socket transport")
        return
    if "\r" in s:
        die("CRLF text; normalise to LF first (build-macos.sh does)")

    # 1. The shim, after the Windows includes.
    anchor = ('#if defined(NDS_ENABLE_PCAP_BACKEND) && defined(_WIN32)\n'
              '#include <windows.h>\n#endif\n')
    s = once(s, anchor, anchor + SHIM, "socket shim")

    # 2. The class region: from LocalMpTransport to the next transport class.
    a_tok, b_tok = "class LocalMpTransport {", "class LocalWfcPeerBridge {"
    if s.count(a_tok) != 1 or s.count(b_tok) != 1:
        die("transport class boundaries not unique")
    a, b = s.index(a_tok), s.index(b_tok)
    if not a < b:
        die("transport classes out of order")
    head, region, tail = s[:a], s[a:b], s[b:]

    # 2a. Admit POSIX wherever the class is fenced for Windows.
    fences = len(re.findall(r"^\s*#ifdef _WIN32\s*$", region, flags=re.M))
    if fences < 10:
        die("expected at least 10 _WIN32 fences in LocalMpTransport, found %d" % fences)
    region = re.sub(r"^(\s*)#ifdef _WIN32\s*$",
                    r"\1#if defined(_WIN32) || defined(LB_POSIX_SOCKETS)",
                    region, flags=re.M)

    # 2b. SIO_UDP_CONNRESET is a Windows-only ioctl.
    region = once(region,
        "        BOOL reset_enabled = FALSE;\n"
        "        DWORD bytes_returned = 0;\n"
        "        WSAIoctl(socket_, SIO_UDP_CONNRESET, &reset_enabled,\n"
        "                 sizeof(reset_enabled), nullptr, 0, &bytes_returned,\n"
        "                 nullptr, nullptr);\n",
        "#ifdef _WIN32\n"
        "        BOOL reset_enabled = FALSE;\n"
        "        DWORD bytes_returned = 0;\n"
        "        WSAIoctl(socket_, SIO_UDP_CONNRESET, &reset_enabled,\n"
        "                 sizeof(reset_enabled), nullptr, 0, &bytes_returned,\n"
        "                 nullptr, nullptr);\n"
        "#endif\n",
        "SIO_UDP_CONNRESET")

    # 2c. Non-blocking mode.
    region = once(region,
        "        u_long nonblocking = 1;\n"
        "        if (ioctlsocket(socket_, FIONBIO, &nonblocking) == SOCKET_ERROR) {\n",
        "#ifdef _WIN32\n"
        "        u_long nonblocking = 1;\n"
        "        const int lb_nb = ioctlsocket(socket_, FIONBIO, &nonblocking);\n"
        "#else\n"
        "        const int lb_nb = lb_set_nonblocking(socket_);\n"
        "#endif\n"
        "        if (lb_nb == SOCKET_ERROR) {\n",
        "non-blocking mode")

    # 2d. select() wants nfds on POSIX (Windows ignores it).
    region = once(region, "::select(0, &lb_rd, nullptr, nullptr, &lb_tv);",
                  "::select(static_cast<int>(socket_) + 1, &lb_rd, nullptr,"
                  " nullptr, &lb_tv);", "select nfds")

    # 2e. recvfrom's length is a socklen_t (an int typedef in Winsock).
    region = once(region, "            int from_len = sizeof(from);\n",
                  "            socklen_t from_len = sizeof(from);\n", "recvfrom length")

    s = head + region + tail

    # 3. The per-index instance claim, outside the class.
    s = once(s, CLAIM_OLD, CLAIM_NEW, "instance claim")

    open(path, "w", encoding="utf-8", newline="").write(s)
    print("  wifi_net.cpp: local-wireless UDP transport enabled for POSIX (%d fences)" % fences)


if __name__ == "__main__":
    main()

