#!/usr/bin/env python3
"""Let a host reach more than one remote machine (LAN play on several machines).

    python3 port/runner/multi_peer.py <assembled>/runner/src/wifi_net.cpp

WHY. LocalMpTransport keeps ONE remote peer: a listening host learns the first
foreign address that talks to it and sends only there. The game's host-level
wireless (lb_vwh.cpp) serves a host plus its clients, keyed by a random session
id, so the limit is this transport: a second client on another machine is never
sent anything, and no third machine can join.

WHAT. A listening host that already has a peer also remembers up to four more
remote addresses (any well-formed foreign datagram, the same rule the first
peer is learned by), sends every datagram to them as well, and forgets one that
has been silent for 30 s. The wire format is NOT touched: a datagram is
byte-identical, so a build with this change and a build without it still talk
(a Windows host without it simply serves one remote machine, as before).
With one peer the behaviour is exactly the old one.

FOUR, not three, so the transport is never the narrow part of a session: a
4-console lobby needs the host to serve 3 remote machines, and the fourth slot
is the headroom for a machine that has joined but not yet been seated. The
lobby's own size is lb_vwh.cpp's station count, not this constant.

Platform-neutral on purpose: the added code uses only calls the surrounding
code already uses (sendto, sockaddr_in, htons, ntohs), inside the existing
fences, so it builds wherever the transport does (Winsock or POSIX). Run it
BEFORE posix_sockets.py. Anchors must appear exactly once; a miss is a hard
error. Idempotent.
"""

import sys

MEMBERS = r'''    bool lb_peer_learned_ = false;
    /* multi-peer (port/runner/multi_peer.py): more remote machines. */
    struct LbExtraPeer {
        uint32_t ip;
        uint16_t port;
        std::chrono::steady_clock::time_point heard;
    };
    std::vector<LbExtraPeer> lb_extra_;
    static constexpr size_t kLbMaxExtra = 4;
    void LbTouchPeer(const sockaddr_in& from) {
        if (!lb_listen_ || lb_peer_ip_ == 0u) return;   /* first peer: old path */
        const uint32_t ip = from.sin_addr.s_addr;
        const uint16_t port = ntohs(from.sin_port);
        if (ip == lb_peer_ip_ && port == lb_peer_port_) return;
        const auto now = std::chrono::steady_clock::now();
        for (auto& e : lb_extra_)
            if (e.ip == ip && e.port == port) { e.heard = now; return; }
        for (size_t i = 0; i < lb_extra_.size();) {
            if (now - lb_extra_[i].heard > std::chrono::seconds(30))
                lb_extra_.erase(lb_extra_.begin() + static_cast<std::ptrdiff_t>(i));
            else
                ++i;
        }
        if (lb_extra_.size() >= kLbMaxExtra) return;
        lb_extra_.push_back({ip, port, now});
        melonDS::Platform::Log(melonDS::Platform::Info,
            "[local_mp] another peer learned %u.%u.%u.%u:%u (%u remote)\n",
            (unsigned)(ip & 0xFFu), (unsigned)((ip >> 8) & 0xFFu),
            (unsigned)((ip >> 16) & 0xFFu), (unsigned)((ip >> 24) & 0xFFu),
            (unsigned)port, (unsigned)(lb_extra_.size() + 1u));
    }
'''

SEND = r'''        /* multi-peer: the other remote machines a host has learned. */
        if (!lb_relay_direct_off() && lb_peer_ip_ != 0u && !lb_extra_.empty()) {
            const auto lb_now = std::chrono::steady_clock::now();
            for (const auto& e : lb_extra_) {
                if (lb_now - e.heard > std::chrono::seconds(30)) continue;
                sockaddr_in rm{};
                rm.sin_family = AF_INET;
                rm.sin_addr.s_addr = e.ip;
                rm.sin_port = htons(e.port);
                if (::sendto(socket_,
                             reinterpret_cast<const char*>(datagram.data()),
                             static_cast<int>(datagram.size()), 0,
                             reinterpret_cast<sockaddr*>(&rm),
                             sizeof(rm)) != SOCKET_ERROR)
                    sent = len;
            }
        }
'''


def die(msg):
    print("multi_peer: " + msg, file=sys.stderr)
    sys.exit(1)


def once(text, old, new, what):
    n = text.count(old)
    if n != 1:
        die("anchor for '%s' found %d times (expected exactly 1)" % (what, n))
    return text.replace(old, new, 1)


def main():
    if len(sys.argv) != 2:
        die("usage: multi_peer.py <wifi_net.cpp>")
    path = sys.argv[1]
    s = open(path, encoding="utf-8", newline="").read()
    if "LbTouchPeer" in s:
        print("  wifi_net.cpp already carries the multi-peer change")
        return
    if "\r" in s:
        die("CRLF text; normalise to LF first")
    s = once(s, "    bool lb_peer_learned_ = false;\n", MEMBERS, "members")
    s = once(s,
             "            if (lb_listen_ && lb_peer_ip_ == 0u && !sibling && !lb_relayed) {\n",
             "            if (!sibling && !lb_relayed) LbTouchPeer(from);   /* multi-peer */\n"
             "            if (lb_listen_ && lb_peer_ip_ == 0u && !sibling && !lb_relayed) {\n",
             "learn")
    s = once(s, "        /* docs/424: and to the relay, while it carries someone. */\n",
             SEND + "        /* docs/424: and to the relay, while it carries someone. */\n",
             "send")
    s = once(s, "        lb_peer_ip_ = ip_be;\n        lb_peer_port_ = port;\n",
             "        lb_peer_ip_ = ip_be;\n        lb_peer_port_ = port;\n"
             "        if (ip_be == 0u) lb_extra_.clear();   /* multi-peer */\n",
             "set peer")
    s = once(s, "        lb_listen_ = on;\n",
             "        lb_listen_ = on;\n        if (!on) lb_extra_.clear();   /* multi-peer */\n",
             "set listen")
    open(path, "w", encoding="utf-8", newline="").write(s)
    print("  wifi_net.cpp: a host can serve several remote machines")


if __name__ == "__main__":
    main()
