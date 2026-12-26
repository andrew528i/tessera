use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const VIRTUAL: [&str; 22] = [
    "docker", "veth", "virbr", "br-", "tun", "tap", "wg", "tailscale", "zt", "ygg", "ppp", "nordlynx", "proton", "wwan", "rmnet", "ccmni", "v4-", "virtualbox", "vmware", "openvpn", "mullvad", "ipsec",
];
const VPN: [&str; 9] = ["tun", "wg", "tailscale", "ppp", "nordlynx", "proton", "ipsec", "openvpn", "mullvad"];
#[cfg(not(windows))]
const NEIGHBOURS: &str = "/proc/net/arp";
const MAX_NEIGHBOURS: usize = 32;
#[cfg(not(windows))]
const COMPLETE: u32 = 0x2;

pub fn is_virtual(interface: &str) -> bool {
    named(interface, &VIRTUAL)
}

fn named(interface: &str, prefixes: &[&str]) -> bool {
    let interface = interface.to_ascii_lowercase();
    prefixes.iter().any(|prefix| interface.starts_with(prefix))
}

pub fn rank(ip: Ipv4Addr) -> u8 {
    match ip.octets() {
        [192, 168, ..] => 0,
        [10, ..] => 1,
        [172, second, ..] if (16..32).contains(&second) => 2,
        _ => 3,
    }
}

pub fn own_addresses(limit: usize) -> Vec<IpAddr> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    choose(interfaces.iter().filter(|interface| interface.is_oper_up()).map(|interface| (interface.name.as_str(), interface.ip())), limit)
}

fn choose<'a>(interfaces: impl Iterator<Item = (&'a str, IpAddr)>, limit: usize) -> Vec<IpAddr> {
    let mut chosen: Vec<IpAddr> = interfaces
        .filter(|(name, _)| !is_virtual(name))
        .map(|(_, ip)| ip)
        .filter(|ip| match ip {
            IpAddr::V4(v4) => !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified(),
            IpAddr::V6(v6) => !v6.is_loopback() && !v6.is_unicast_link_local() && !v6.is_unspecified(),
        })
        .collect();
    chosen.sort_by_key(|ip| match ip {
        IpAddr::V4(v4) => (0, rank(*v4), *ip),
        IpAddr::V6(v6) => (1, u8::from(!v6.is_unique_local()), *ip),
    });
    chosen.dedup();
    if chosen.iter().any(IpAddr::is_ipv4) {
        chosen.retain(IpAddr::is_ipv4);
    }
    chosen.truncate(limit);
    chosen
}

pub fn is_near(ip: IpAddr) -> bool {
    is_private(ip) || if_addrs::get_if_addrs().unwrap_or_default().iter().any(|interface| shares_network(&interface.addr, ip))
}

pub fn shares_any(addresses: &[IpAddr]) -> bool {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    interfaces.iter().filter(|interface| !is_virtual(&interface.name)).any(|interface| addresses.iter().any(|ip| shares_network(&interface.addr, *ip)))
}

pub fn on_vpn() -> bool {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    interfaces.iter().any(|interface| interface.is_oper_up() && named(&interface.name, &VPN))
}

fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

fn shares_network(own: &if_addrs::IfAddr, ip: IpAddr) -> bool {
    match (own, ip) {
        (if_addrs::IfAddr::V4(own), IpAddr::V4(ip)) => same_v4(own.ip, own.netmask, ip),
        (if_addrs::IfAddr::V6(own), IpAddr::V6(ip)) => same_v6(own.ip, own.netmask, ip),
        _ => false,
    }
}

fn same_v4(own: Ipv4Addr, mask: Ipv4Addr, ip: Ipv4Addr) -> bool {
    let mask = u32::from(mask);
    mask != 0 && u32::from(own) & mask == u32::from(ip) & mask
}

fn same_v6(own: Ipv6Addr, mask: Ipv6Addr, ip: Ipv6Addr) -> bool {
    let mask = u128::from(mask);
    mask != 0 && u128::from(own) & mask == u128::from(ip) & mask
}

#[cfg(windows)]
pub fn neighbours() -> Vec<IpAddr> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIpNetTable2, MIB_IPNET_TABLE2};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, NlnsDelay, NlnsPermanent, NlnsProbe, NlnsReachable, NlnsStale};
    let mut table: *mut MIB_IPNET_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIpNetTable2(AF_INET, &mut table) } != 0 {
        return Vec::new();
    }
    let rows = unsafe { std::slice::from_raw_parts((&raw const (*table).Table).cast::<windows_sys::Win32::NetworkManagement::IpHelper::MIB_IPNET_ROW2>(), (*table).NumEntries as usize) };
    let found = rows
        .iter()
        .filter(|row| [NlnsProbe, NlnsDelay, NlnsStale, NlnsReachable, NlnsPermanent].contains(&row.State))
        .map(|row| IpAddr::V4(Ipv4Addr::from(u32::from_be(unsafe { row.Address.Ipv4.sin_addr.S_un.S_addr }))))
        .filter(|ip| shares_any(&[*ip]))
        .collect();
    unsafe { FreeMibTable(table.cast()) };
    bounded(found)
}

#[cfg(not(windows))]
pub fn neighbours() -> Vec<IpAddr> {
    std::fs::read_to_string(NEIGHBOURS).map(|table| parse_neighbours(&table)).unwrap_or_default()
}

#[cfg(not(windows))]
fn parse_neighbours(table: &str) -> Vec<IpAddr> {
    let found = table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let columns: Vec<&str> = line.split_whitespace().collect();
            let [ip, _, flags, _, _, device] = columns[..] else {
                return None;
            };
            let flags = u32::from_str_radix(flags.trim_start_matches("0x"), 16).ok()?;
            let ip: IpAddr = ip.parse().ok()?;
            (flags & COMPLETE != 0 && !is_virtual(device) && is_private(ip)).then_some(ip)
        })
        .collect();
    bounded(found)
}

fn bounded(mut found: Vec<IpAddr>) -> Vec<IpAddr> {
    found.retain(|ip| is_private(*ip) && !matches!(ip, IpAddr::V4(v4) if v4.is_broadcast() || v4.is_multicast()));
    found.sort();
    found.dedup();
    found.truncate(MAX_NEIGHBOURS);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ips(list: &[&str]) -> Vec<IpAddr> {
        list.iter().map(|ip| ip.parse().unwrap()).collect()
    }

    #[test]
    fn a_code_offers_real_networks_first_and_no_tunnels() {
        let interfaces = [
            ("lo", "127.0.0.1"),
            ("wg0", "10.8.0.2"),
            ("docker0", "172.17.0.1"),
            ("rmnet_data0", "10.120.4.9"),
            ("ipsec1", "10.60.1.8"),
            ("tun0", "10.2.0.2"),
            ("wlan0", "fe80::1"),
            ("wlan0", "2001:db8::7"),
            ("wlan0", "fd00::7"),
            ("enp1s0", "10.0.0.7"),
            ("wlan0", "192.168.1.20"),
        ];
        let parsed = || interfaces.iter().map(|(name, ip)| (*name, ip.parse::<IpAddr>().unwrap()));
        assert_eq!(choose(parsed(), 4), ips(&["192.168.1.20", "10.0.0.7"]));
        let modern = parsed().filter(|(_, ip)| ip.is_ipv6());
        assert_eq!(choose(modern, 4), ips(&["fd00::7", "2001:db8::7"]), "IPv6 only where there is nothing shorter");
        assert_eq!(choose(parsed(), 1), ips(&["192.168.1.20"]));
    }

    #[test]
    fn only_addresses_of_the_own_networks_are_near() {
        for near in ["192.168.7.7", "10.9.9.9", "172.16.0.1", "169.254.1.1", "fd00::1", "fe80::1", "127.0.0.1"] {
            assert!(is_near(near.parse().unwrap()), "{near}");
        }
        for far in ["203.0.113.7", "198.51.100.1", "2001:db8:ffff::1"] {
            assert!(!is_near(far.parse().unwrap()), "{far}");
        }
        let mask = "255.255.255.0".parse().unwrap();
        assert!(same_v4("203.0.113.9".parse().unwrap(), mask, "203.0.113.7".parse().unwrap()));
        assert!(!same_v4("203.0.114.9".parse().unwrap(), mask, "203.0.113.7".parse().unwrap()));
        assert!(!same_v4("203.0.113.9".parse().unwrap(), Ipv4Addr::UNSPECIFIED, "8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn adapters_of_windows_programs_are_virtual_too() {
        for name in ["vEthernet (WSL (Hyper-V firewall))", "VirtualBox Host-Only Network", "VMware Network Adapter VMnet8", "OpenVPN TAP-Windows6", "Tailscale", "ProtonVPN"] {
            assert!(is_virtual(name), "{name}");
        }
        for name in ["Ethernet", "Wi-Fi", "Беспроводная сеть", "wlan0", "enp1s0", "en0"] {
            assert!(!is_virtual(name), "{name}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn neighbours_are_private_answered_and_bounded() {
        let head = "IP address       HW type     Flags       HW address            Mask     Device\n";
        let table = format!(
            "{head}192.168.1.5      0x1         0x2         aa:bb:cc:dd:ee:01     *        wlan0\n\
             192.168.1.6      0x1         0x0         00:00:00:00:00:00     *        wlan0\n\
             203.0.113.5      0x1         0x2         aa:bb:cc:dd:ee:02     *        eth0\n\
             172.17.0.2       0x1         0x2         aa:bb:cc:dd:ee:03     *        docker0\n"
        );
        assert_eq!(parse_neighbours(&table), ips(&["192.168.1.5"]));
        let crowd: String = (0..200).map(|host| format!("10.0.0.{host} 0x1 0x2 aa:bb:cc:dd:ee:ff * eth0\n")).collect();
        assert_eq!(parse_neighbours(&format!("{head}{crowd}")).len(), MAX_NEIGHBOURS);
        assert!(parse_neighbours("").is_empty());
    }
}
