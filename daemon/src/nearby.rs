use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};

use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo};
use tessera_net::lan::{is_virtual, rank};

use crate::state::address;

const TYPE: &str = "_tessera._tcp.local.";
const FINGERPRINT: &str = "fp";
const NAME_BYTES: usize = 16;
const HOST_TYPE: &str = "_tessera-join._tcp.local.";
const TAG: &str = "tag";

pub struct Nearby {
    mdns: ServiceDaemon,
    advertised: Mutex<Option<String>>,
    found: Arc<Mutex<BTreeMap<String, Vec<String>>>>,
    hosting: Mutex<Option<String>>,
    hosts: Mutex<Option<Arc<Mutex<BTreeMap<String, Vec<String>>>>>>,
}

impl Nearby {
    pub fn start(changed: impl Fn() + Send + 'static) -> Result<Self, String> {
        let mdns = ServiceDaemon::new().map_err(|error| error.to_string())?;
        let found = watch(&mdns, TYPE, FINGERPRINT, changed)?;
        Ok(Self { mdns, advertised: Mutex::default(), found, hosting: Mutex::default(), hosts: Mutex::default() })
    }

    pub fn advertise(&self, fingerprint: &str, port: u16) -> Result<(), String> {
        self.unadvertise();
        let name = instance(fingerprint);
        let info = ServiceInfo::new(TYPE, &name, &format!("{name}.local."), "", port, &[(FINGERPRINT, fingerprint)][..])
            .map_err(|error| error.to_string())?
            .enable_addr_auto();
        let fullname = info.get_fullname().to_owned();
        self.mdns.register(info).map_err(|error| error.to_string())?;
        *lock(&self.advertised) = Some(fullname);
        Ok(())
    }

    pub fn unadvertise(&self) {
        if let Some(name) = lock(&self.advertised).take() {
            let _ = self.mdns.unregister(&name);
        }
    }

    pub fn host(&self, tag: &str, port: u16) -> Result<(), String> {
        self.unhost();
        let name = format!("join-{tag}");
        let info = ServiceInfo::new(HOST_TYPE, &name, &format!("{name}.local."), "", port, &[(TAG, tag)][..])
            .map_err(|error| error.to_string())?
            .enable_addr_auto();
        let fullname = info.get_fullname().to_owned();
        self.mdns.register(info).map_err(|error| error.to_string())?;
        *lock(&self.hosting) = Some(fullname);
        Ok(())
    }

    pub fn unhost(&self) {
        if let Some(name) = lock(&self.hosting).take() {
            let _ = self.mdns.unregister(&name);
        }
    }

    pub fn hosts(&self, tags: &[String]) -> Vec<SocketAddr> {
        let mut hosts = lock(&self.hosts);
        if hosts.is_none() {
            *hosts = watch(&self.mdns, HOST_TYPE, TAG, || {}).ok();
        }
        let Some(found) = hosts.as_ref() else {
            return Vec::new();
        };
        let found = lock(found);
        tags.iter().filter_map(|tag| found.get(tag)).flatten().filter_map(|address| address.parse().ok()).collect()
    }

    pub fn stop_hosts(&self) {
        if lock(&self.hosts).take().is_some() {
            let _ = self.mdns.stop_browse(HOST_TYPE);
        }
    }

    pub fn addresses(&self, fingerprint: &str) -> Vec<String> {
        let own = own_ips();
        lock(&self.found)
            .get(fingerprint)
            .map(|addresses| addresses.iter().filter(|address| !is_own(address, &own)).cloned().collect())
            .unwrap_or_default()
    }
}

fn watch(mdns: &ServiceDaemon, service: &str, key: &'static str, changed: impl Fn() + Send + 'static) -> Result<Arc<Mutex<BTreeMap<String, Vec<String>>>>, String> {
    let events = mdns.browse(service).map_err(|error| error.to_string())?;
    let found = Arc::new(Mutex::new(BTreeMap::new()));
    let seen = found.clone();
    std::thread::Builder::new()
        .name("tessera-nearby".into())
        .spawn(move || {
            let mut owners: BTreeMap<String, String> = BTreeMap::new();
            while let Ok(event) = events.recv() {
                match event {
                    ServiceEvent::ServiceResolved(service) => {
                        if remember(&mut owners, &seen, &service, key) {
                            changed();
                        }
                    }
                    ServiceEvent::ServiceRemoved(_, fullname) => {
                        if let Some(owner) = owners.remove(&fullname) {
                            lock(&seen).remove(&owner);
                        }
                    }
                    _ => {}
                }
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(found)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn remember(owners: &mut BTreeMap<String, String>, found: &Mutex<BTreeMap<String, Vec<String>>>, service: &ResolvedService, key: &str) -> bool {
    let Some(owner) = service.get_property_val_str(key).map(str::to_owned) else {
        return false;
    };
    let ips: Vec<IpAddr> = service.get_addresses().iter().map(|ip| ip.to_ip_addr()).collect();
    let addresses = reachable(&ips, service.get_port());
    if addresses.is_empty() {
        return false;
    }
    owners.insert(service.get_fullname().to_owned(), owner.clone());
    lock(found).insert(owner, addresses.clone()).is_none_or(|known| known != addresses)
}

fn instance(fingerprint: &str) -> String {
    let short: String = fingerprint.bytes().take(NAME_BYTES).map(|byte| format!("{byte:02x}")).collect();
    format!("tessera-{short}")
}

pub fn reachable(ips: &[IpAddr], port: u16) -> Vec<String> {
    let mut usable: Vec<&IpAddr> = ips
        .iter()
        .filter(|ip| match ip {
            IpAddr::V4(v4) => !v4.is_loopback() && !v4.is_unspecified() && !v4.is_link_local(),
            IpAddr::V6(v6) => !v6.is_loopback() && !v6.is_unspecified() && !v6.is_unicast_link_local(),
        })
        .collect();
    usable.sort_by_key(|ip| match ip {
        IpAddr::V4(v4) => (0, rank(*v4), ip.to_string()),
        IpAddr::V6(_) => (1, 0, ip.to_string()),
    });
    usable.into_iter().map(|ip| address(&ip.to_string(), port)).collect()
}

fn own_ips() -> Vec<IpAddr> {
    if_addrs::get_if_addrs().map(|interfaces| interfaces.iter().map(|interface| interface.ip()).collect()).unwrap_or_default()
}

fn is_own(address: &str, own: &[IpAddr]) -> bool {
    let host = address.rsplit_once(':').map_or(address, |(host, _)| host).trim_start_matches('[').trim_end_matches(']');
    host.parse::<IpAddr>().is_ok_and(|ip| own.contains(&ip))
}

pub fn lan_address() -> Option<String> {
    let interfaces = if_addrs::get_if_addrs().ok()?;
    pick(interfaces.iter().filter(|interface| interface.is_oper_up()).map(|interface| (interface.name.as_str(), interface.ip())))
}

pub fn pick<'a>(interfaces: impl Iterator<Item = (&'a str, IpAddr)>) -> Option<String> {
    interfaces
        .filter(|(name, _)| !is_virtual(name))
        .filter_map(|(_, ip)| match ip {
            IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified() => Some(v4),
            _ => None,
        })
        .min_by_key(|v4| rank(*v4))
        .map(|v4| v4.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_or_moved_device_is_reported_once_so_the_waiting_sync_starts_again() {
        let service = |ip: &str| {
            ServiceInfo::new(TYPE, "tessera-ab", "tessera-ab.local.", ip, 7700, &[(FINGERPRINT, "phone")][..]).unwrap().as_resolved_service()
        };
        let (mut owners, found) = (BTreeMap::new(), Mutex::new(BTreeMap::new()));
        assert!(remember(&mut owners, &found, &service("192.168.1.20"), FINGERPRINT), "the first address of a device");
        assert!(!remember(&mut owners, &found, &service("192.168.1.20"), FINGERPRINT), "the same announcement again changes nothing");
        assert!(remember(&mut owners, &found, &service("192.168.1.77"), FINGERPRINT), "the device moved to another address");
        assert!(!remember(&mut owners, &found, &service("127.0.0.1"), FINGERPRINT), "an address nobody can reach is no news");
        assert_eq!(lock(&found)["phone"], ["192.168.1.77:7700"]);
    }

    #[test]
    fn the_home_network_address_is_chosen_over_bridges_tunnels_and_public_ones() {
        let interfaces = [
            ("lo", "127.0.0.1"),
            ("docker0", "172.17.0.1"),
            ("ygg0", "200:1::1"),
            ("enp6s0", "203.0.113.7"),
            ("wlan0", "192.168.1.20"),
            ("wg0", "10.8.0.2"),
        ];
        let parsed = interfaces.iter().map(|(name, ip)| (*name, ip.parse::<IpAddr>().unwrap()));
        assert_eq!(pick(parsed).as_deref(), Some("192.168.1.20"));
        let only_public = [("eth0", "203.0.113.7".parse::<IpAddr>().unwrap())];
        assert_eq!(pick(only_public.into_iter()).as_deref(), Some("203.0.113.7"));
        assert_eq!(pick([("lo", "127.0.0.1".parse::<IpAddr>().unwrap())].into_iter()), None, "loopback alone reaches nobody");
    }

    #[test]
    fn a_found_device_is_tried_on_every_address_home_ipv4_first_and_never_loopback_or_link_local() {
        let ips = |list: &[&str]| list.iter().map(|ip| ip.parse::<IpAddr>().unwrap()).collect::<Vec<_>>();
        assert_eq!(
            reachable(&ips(&["fe80::1", "fd00::5", "10.0.2.15", "192.168.1.9", "169.254.3.3"]), 7700),
            ["192.168.1.9:7700", "10.0.2.15:7700", "[fd00::5]:7700"],
        );
        assert!(reachable(&ips(&["127.0.0.1", "::1", "fe80::1"]), 7700).is_empty());
    }

    #[test]
    fn this_device_never_dials_its_own_addresses() {
        let own = ["10.0.2.15".parse::<IpAddr>().unwrap(), "fd00::5".parse::<IpAddr>().unwrap()];
        assert!(is_own("10.0.2.15:7700", &own));
        assert!(is_own("[fd00::5]:7700", &own));
        assert!(!is_own("192.168.1.9:7700", &own));
        assert!(!is_own("desk.local:7700", &own));
    }

    #[test]
    fn instance_names_are_valid_host_labels_and_differ_per_device() {
        let first = instance("Ab_-9xYzAb_-9xYzAb_-9xYzAb_-9xYzAb_-9xYzAbc");
        assert!(first.len() <= 63 && first.chars().all(|character| character.is_ascii_alphanumeric() || character == '-'));
        assert_ne!(first, instance("Zb_-9xYzAb_-9xYzAb_-9xYzAb_-9xYzAb_-9xYzAbc"));
    }
}
