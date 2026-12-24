use std::net::IpAddr;

use crate::lan;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Network {
    pub local: bool,
    pub mobile: bool,
    pub vpn: bool,
    pub allowed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    NotAllowed,
    MobileData,
    NoNetwork,
    OtherNetwork,
    NoAnswer,
}

impl Network {
    pub fn of_this_computer() -> Self {
        Self { local: !lan::own_addresses(1).is_empty(), mobile: false, vpn: lan::on_vpn(), allowed: true }
    }

    pub fn missing(&self) -> Option<Obstacle> {
        match self {
            Self { local: true, allowed: false, .. } => Some(Obstacle::NotAllowed),
            Self { local: true, .. } => None,
            Self { mobile: true, .. } => Some(Obstacle::MobileData),
            _ => Some(Obstacle::NoNetwork),
        }
    }

    pub fn obstacle(&self, addresses: &[IpAddr], unanswered: bool) -> Option<Obstacle> {
        self.missing().or_else(|| unanswered.then(|| if lan::shares_any(addresses) { Obstacle::NoAnswer } else { Obstacle::OtherNetwork }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIFI: Network = Network { local: true, mobile: false, vpn: false, allowed: true };

    #[test]
    fn what_the_device_already_knows_is_said_at_once() {
        for (network, expected) in [
            (WIFI, None),
            (Network { mobile: true, ..WIFI }, None),
            (Network { vpn: true, ..WIFI }, None),
            (Network { local: false, mobile: true, ..WIFI }, Some(Obstacle::MobileData)),
            (Network { local: false, mobile: true, vpn: true, ..WIFI }, Some(Obstacle::MobileData)),
            (Network { local: false, ..WIFI }, Some(Obstacle::NoNetwork)),
            (Network { allowed: false, ..WIFI }, Some(Obstacle::NotAllowed)),
            (Network { local: false, mobile: true, allowed: false, ..WIFI }, Some(Obstacle::MobileData)),
        ] {
            assert_eq!(network.missing(), expected, "{network:?}");
            assert_eq!(network.obstacle(&["127.0.0.1".parse().unwrap()], false), expected, "{network:?}");
        }
    }

    #[test]
    fn silence_is_explained_by_where_the_other_device_is() {
        let here: IpAddr = "127.0.0.1".parse().unwrap();
        let elsewhere: IpAddr = "203.0.113.7".parse().unwrap();
        assert_eq!(WIFI.obstacle(&[elsewhere, here], true), Some(Obstacle::NoAnswer), "one shared network is enough");
        assert_eq!(WIFI.obstacle(&[elsewhere], true), Some(Obstacle::OtherNetwork));
        assert_eq!(WIFI.obstacle(&[elsewhere], false), None, "a routed network gets its chance first");
        assert_eq!(Network { local: false, mobile: true, ..WIFI }.obstacle(&[elsewhere], true), Some(Obstacle::MobileData));
    }
}
