// Pure address parsing and adapter selection. Never open a socket or enumerate
// physical interfaces. Exercise production policy separately from loopback tests.
#include "wifi/network.h"
#include <cassert>

int main() {
    using namespace wifi;
    for (auto text : {"10.0.0.2", "172.16.0.1", "172.31.255.254", "192.168.0.5"}) {
        const auto host = Endpoint::parse(text);
        assert(!host.tail && host.family() == AF_INET && host.label() == text);
    }
    for (auto text : {"ts:100.64.0.1", "ts:100.127.255.254", "ts:fd7a:115c:a1e0::1234"}) {
        const auto host = Endpoint::parse(text);
        assert(host.tail && host.label() == text);
    }
    for (auto text : {"", "10.0.0.1:45762", "example.com", "0.0.0.0", "127.0.0.1", "8.8.8.8",
                      "172.15.0.1", "172.32.0.1", "100.64.2.1", "fd7a:115c:a1e0::1",
                      "ts:192.168.1.1", "ts:100.63.255.255", "ts:100.128.0.0", "ts:100.100.100.100",
                      "ts:0.0.0.0", "ts:example.com", "ts:::1", "ts:::ffff:100.64.1.2",
                      "ts:fd7a:115c:a1e0::", "ts:fd7a:115c:a1e0::53", "ts:fd7a:115c:a1e1::1",
                      "ts:fd7a:115c:a1e0::2%eth0", "ts:100.64.1.2/abc", "ts:100.64.1.2\n"}) {
        try { Endpoint::parse(text); assert(false); }
        catch (const std::runtime_error&) {}
    }
    const auto carrier = Endpoint::parse("ts:100.65.3.4");
    const auto v6 = Endpoint::parse("ts:FD7A:115C:A1E0:0:0:0:0:1234");
    assert(v6.sameIP(Endpoint::parse("ts:fd7a:115c:a1e0::1234")));
    assert(!v6.sameIP(carrier) && !carrier.sameIP(Endpoint::parse("ts:100.65.3.5")));
    Adapter adapter;
    adapter.add(carrier.addr());
    assert(!adapter.tailscale());
    adapter.tunnel = true;
    assert(!adapter.tailscale());
    adapter.add(v6.addr());
    assert(adapter.tailscale());
    adapter.tunnel = false;
    assert(!adapter.tailscale());
    adapter.named = true;
    assert(adapter.tailscale());
    assert(availableEndpoints({adapter}).size() == 2);
    Adapter mobile;
    mobile.add(carrier.addr());
    const auto unique = availableEndpoints({mobile, adapter});
    assert(unique.size() == 1 && unique.front().sameIP(v6));
}
