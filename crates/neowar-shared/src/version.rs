//! Version numbers: the one a client names itself by, and the one a release
//! is published under.

use std::fmt;

/// The header in which a client tells the server its version.
pub const CLIENT_VERSION_HEADER: &str = "x-neowar-client-version";

/// The version of this build, the same for every crate of the workspace.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The oldest client the server still answers. Raised in the release that
/// changes what the two say to each other in a way an older client cannot
/// follow.
pub const MIN_CLIENT: Version = Version {
    major: 0,
    minor: 1,
    patch: 0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    /// Reads `1.2.3`, or a release tag `v1.2.3`. Anything else is `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut next = || parts.next()?.parse().ok();
        let version = Version {
            major: next()?,
            minor: next()?,
            patch: next()?,
        };
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_numbers_and_tags_and_compared_by_number() {
        let version = |text| Version::parse(text).unwrap();
        assert_eq!(version("v1.20.3").to_string(), "1.20.3");
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert_eq!(version("v0.2.0"), version("0.2.0"));
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "1.2.3-beta", "V1.2.3"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert!(Version::parse(CURRENT).is_some_and(|current| current >= MIN_CLIENT));
    }
}
