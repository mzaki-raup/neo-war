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
