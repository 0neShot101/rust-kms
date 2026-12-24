//! Keeps one client network from holding every connection slot.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Debug)]
pub(crate) struct Admissions {
    max_per_network: usize,
    open: Mutex<HashMap<IpAddr, usize>>,
}

/// Holds one connection's place until it is dropped.
#[derive(Debug)]
pub(crate) struct Admission {
    admissions: Arc<Admissions>,
    network: IpAddr,
}

impl Admissions {
    pub(crate) fn new(max_per_network: usize) -> Arc<Self> {
        Arc::new(Self {
            max_per_network,
            open: Mutex::default(),
        })
    }

    /// Returns `None` when the client's network already has its share.
    pub(crate) fn admit(self: &Arc<Self>, address: IpAddr) -> Option<Admission> {
        let network = network_of(address);
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);

        let count = open.entry(network).or_default();
        if *count >= self.max_per_network {
            return None;
        }

        *count += 1;
        Some(Admission {
            admissions: Arc::clone(self),
            network,
        })
    }
}

impl Drop for Admission {
    fn drop(&mut self) {
        let mut open = self
            .admissions
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        let Some(count) = open.get_mut(&self.network) else {
            return;
        };

        *count -= 1;
        if *count == 0 {
            open.remove(&self.network);
        }
    }
}

/// An IPv6 host usually owns a whole /64, so its addresses count together.
fn network_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V4(address) => address.into(),
        IpAddr::V6(address) => Ipv6Addr::from_bits(address.to_bits() & (u128::MAX << 64)).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn a_dropped_admission_frees_its_place() {
        let admissions = Admissions::new(1);

        let first = admissions.admit(ip("10.0.0.1")).unwrap();
        assert!(admissions.admit(ip("10.0.0.1")).is_none());
        assert!(admissions.admit(ip("10.0.0.2")).is_some());

        drop(first);
        assert!(admissions.admit(ip("10.0.0.1")).is_some());
        assert!(admissions.open.lock().unwrap().is_empty());
    }

    #[test]
    fn ipv6_addresses_count_per_network() {
        let admissions = Admissions::new(1);
        let _first = admissions.admit(ip("2001:db8::1")).unwrap();

        assert!(admissions.admit(ip("2001:db8::ffff")).is_none());
        assert!(admissions.admit(ip("2001:db8:0:1::1")).is_some());
    }

    #[test]
    fn mapped_ipv4_addresses_count_as_ipv4() {
        let admissions = Admissions::new(1);
        let _first = admissions.admit(ip("::ffff:10.0.0.1")).unwrap();

        assert!(admissions.admit(ip("10.0.0.1")).is_none());
        assert!(admissions.admit(ip("::ffff:10.0.0.2")).is_some());
    }
}
