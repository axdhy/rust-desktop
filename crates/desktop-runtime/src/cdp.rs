use std::{
    net::{Ipv4Addr, TcpListener},
    num::NonZeroU16,
    sync::OnceLock,
};

static PREFERRED: OnceLock<Option<NonZeroU16>> = OnceLock::new();
static ARGUMENTS: OnceLock<Option<String>> = OnceLock::new();

pub(super) fn configure(port: NonZeroU16) -> bool {
    PREFERRED.set(Some(port)).is_ok()
}

fn first_port(raw: Option<&str>, preferred: Option<NonZeroU16>) -> u16 {
    raw.and_then(|s| s.parse::<NonZeroU16>().ok())
        .or(preferred)
        .map_or(9222, NonZeroU16::get)
}

fn select(first: u16, available: impl Fn(u16) -> bool) -> Option<u16> {
    (first..=first.saturating_add(100)).find(|&port| available(port))
}

fn available(port: u16) -> bool {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok()
}

pub(super) fn arguments() -> Option<&'static str> {
    ARGUMENTS.get_or_init(|| {
        let preferred = *PREFERRED.get_or_init(|| None);
        let raw = std::env::var("RUST_DESKTOP_CDP_PORT").ok();
        let first = first_port(raw.as_deref(), preferred);
        let Some(port) = select(first, available) else {
            eprintln!("[desktop] No available local CDP port");
            return None;
        };
        eprintln!("[desktop] Requested CDP http://127.0.0.1:{port}/json/list");
        // Custom arguments replace Wry defaults, including media autoplay.
        Some(format!("--autoplay-policy=no-user-gesture-required --remote-debugging-address=127.0.0.1 --remote-debugging-port={port}"))
    }).as_deref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preference_and_validation() {
        let preferred = NonZeroU16::new(9527);
        assert_eq!(first_port(None, None), 9222);
        assert_eq!(first_port(Some("1234"), preferred), 1234);
        for raw in ["0", "65536", "9222 --other", ""] {
            assert_eq!(first_port(Some(raw), preferred), 9527);
        }
    }

    #[test]
    fn bounded_fallback() {
        let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = held.local_addr().unwrap().port();
        assert!(!available(port));
        assert_eq!(select(9222, |n| n > 9222), Some(9223));
        assert_eq!(select(9222, |n| n > 9322), None);
        assert_eq!(select(65535, |_| false), None);
    }
}
