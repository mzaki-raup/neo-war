//! Limits failed login attempts per username and per client address.
//!
//! Kept in memory: a restart forgets failures, which is acceptable for a
//! single server process.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;

use chrono::{DateTime, Duration, Utc};

const WINDOW_MINUTES: i64 = 15;
const MAX_FAILURES_PER_USERNAME: u32 = 5;
const MAX_FAILURES_PER_ADDRESS: u32 = 20;

/// The address a request came from. Behind a reverse proxy every
/// connection is the proxy's, so when `peer` is the proxy the server was
/// told to trust, the address is the last one in `X-Forwarded-For`: the
/// one that proxy wrote. Anything earlier in the header came from the
/// client and is ignored, as is the whole header from anyone else.
pub fn client_address(
    peer: IpAddr,
    forwarded_for: Option<&str>,
    trusted_proxy: Option<IpAddr>,
) -> IpAddr {
    if trusted_proxy != Some(peer) {
        return peer;
    }
    forwarded_for
        .and_then(|header| header.rsplit(',').next())
        .and_then(|last| last.trim().parse().ok())
        .unwrap_or(peer)
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Username(String),
    Address(IpAddr),
}

impl Key {
    fn limit(&self) -> u32 {
        match self {
            Key::Username(_) => MAX_FAILURES_PER_USERNAME,
            Key::Address(_) => MAX_FAILURES_PER_ADDRESS,
        }
    }
}

struct Failures {
    first_at: DateTime<Utc>,
    count: u32,
}

#[derive(Default)]
pub struct LoginLimiter(Mutex<HashMap<Key, Failures>>);

impl LoginLimiter {
    /// False while either the username or the address has too many recent failures.
    pub fn allows(&self, username: &str, address: IpAddr, now: DateTime<Utc>) -> bool {
        let mut map = self.0.lock().unwrap();
        map.retain(|_, failures| now - failures.first_at < Duration::minutes(WINDOW_MINUTES));
        [Key::Username(username.into()), Key::Address(address)]
            .iter()
            .all(|key| {
                map.get(key)
                    .is_none_or(|failures| failures.count < key.limit())
            })
    }

    pub fn record_failure(&self, username: &str, address: IpAddr, now: DateTime<Utc>) {
        let mut map = self.0.lock().unwrap();
        for key in [Key::Username(username.into()), Key::Address(address)] {
            map.entry(key)
                .or_insert(Failures {
                    first_at: now,
                    count: 0,
                })
                .count += 1;
        }
    }

    pub fn record_success(&self, username: &str) {
        self.0
            .lock()
            .unwrap()
            .remove(&Key::Username(username.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn with_no_trusted_proxy_the_header_is_ignored() {
        let peer = ip("203.0.113.7");
        assert_eq!(client_address(peer, Some("10.0.0.1"), None), peer);
        assert_eq!(client_address(peer, None, None), peer);
    }

    #[test]
    fn the_header_is_believed_only_from_the_trusted_proxy() {
        let proxy = ip("172.18.0.2");
        let other = ip("203.0.113.7");
        assert_eq!(
            client_address(proxy, Some("10.0.0.1"), Some(proxy)),
            ip("10.0.0.1")
        );
        assert_eq!(client_address(other, Some("10.0.0.1"), Some(proxy)), other);
    }

    #[test]
    fn only_the_entry_the_proxy_wrote_counts() {
        let proxy = ip("172.18.0.2");
        let forged = Some("1.2.3.4, 10.0.0.1");
        assert_eq!(client_address(proxy, forged, Some(proxy)), ip("10.0.0.1"));
        assert_eq!(
            client_address(proxy, Some("2001:db8::1"), Some(proxy)),
            ip("2001:db8::1")
        );
    }

    #[test]
    fn a_missing_or_unreadable_header_falls_back_to_the_proxy() {
        let proxy = ip("172.18.0.2");
        assert_eq!(client_address(proxy, None, Some(proxy)), proxy);
        assert_eq!(client_address(proxy, Some("unknown"), Some(proxy)), proxy);
        assert_eq!(client_address(proxy, Some(""), Some(proxy)), proxy);
    }
}
