//! Bounded per-process sliding windows for single-instance development.
use super::Failure;
use std::{
    collections::{HashMap, VecDeque},
    net::IpAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Hash, Eq, PartialEq)]
enum Key {
    Register(IpAddr),
    Verify(IpAddr),
    Pickup(IpAddr),
    ResendIp(IpAddr),
    ResendAddress(String),
    Refresh(IpAddr),
    Logout(IpAddr),
    HouseholdIp(IpAddr),
    HouseholdAccount(uuid::Uuid),
    ProfileIp(IpAddr),
    ProfileAccount(uuid::Uuid),
    Principal(uuid::Uuid),
    Login(IpAddr),
    Account(String),
}

#[derive(Default, Clone)]
pub(super) struct Limits(Arc<Mutex<HashMap<Key, VecDeque<Instant>>>>);

impl Limits {
    pub(super) fn verify(&self, ip: IpAddr) -> Result<(), Failure> {
        self.take(Key::Verify(ip.to_canonical()), Instant::now())
    }
    pub(super) fn pickup(&self, ip: IpAddr) -> Result<(), Failure> {
        self.take(Key::Pickup(ip.to_canonical()), Instant::now())
    }
    pub(super) fn resend_ip(&self, ip: IpAddr) -> Result<(), Failure> {
        self.take(Key::ResendIp(ip.to_canonical()), Instant::now())
    }
    pub(super) fn resend_address(&self, email: &str) -> Result<(), Failure> {
        self.take(
            Key::ResendAddress(email.to_ascii_lowercase()),
            Instant::now(),
        )
    }

    pub(super) fn household_ip(&self, ip: IpAddr) -> Result<(), Failure> {
        self.take(Key::HouseholdIp(ip.to_canonical()), Instant::now())
    }

    pub(super) fn household_account(&self, id: uuid::Uuid) -> Result<(), Failure> {
        self.take(Key::HouseholdAccount(id), Instant::now())
    }

    pub(super) fn register(&self, ip: IpAddr) -> Result<(), Failure> {
        self.take(Key::Register(ip.to_canonical()), Instant::now())
    }

    pub(super) fn login(&self, ip: IpAddr) -> Result<(), Failure> {
        self.take(Key::Login(ip.to_canonical()), Instant::now())
    }

    pub(super) fn account(&self, email: &str) -> Result<(), Failure> {
        self.take(Key::Account(email.to_ascii_lowercase()), Instant::now())
    }

    pub(super) fn refresh(&self, ip: IpAddr) -> Result<(), Failure> {
        self.take(Key::Refresh(ip.to_canonical()), Instant::now())
    }

    pub(super) fn logout(&self, ip: IpAddr) -> Result<(), Failure> {
        self.take(Key::Logout(ip.to_canonical()), Instant::now())
    }

    pub(super) fn principal(&self, id: uuid::Uuid) -> Result<(), Failure> {
        self.take(Key::Principal(id), Instant::now())
    }

    pub(super) fn profile_ip(&self, ip: IpAddr) -> Result<(), Failure> {
        self.take(Key::ProfileIp(ip.to_canonical()), Instant::now())
    }
    pub(super) fn profile_account(&self, id: uuid::Uuid) -> Result<(), Failure> {
        self.take(Key::ProfileAccount(id), Instant::now())
    }

    fn take(&self, key: Key, now: Instant) -> Result<(), Failure> {
        let (max, window) = match key {
            Key::ResendIp(_) | Key::ResendAddress(_) | Key::Login(_) | Key::Account(_) => (5, 900),
            _ => (60, 60),
        };
        let window = Duration::from_secs(window);
        let mut all = self.0.lock().map_err(|_| Failure::Unavailable)?;
        // Bound memory under high cardinality. Never evict an active window.
        if all.len() >= 8192 && !all.contains_key(&key) {
            all.retain(|k, q| {
                let ttl = if !matches!(
                    k,
                    Key::ResendIp(_) | Key::ResendAddress(_) | Key::Login(_) | Key::Account(_)
                ) {
                    60
                } else {
                    900
                };
                q.back()
                    .is_some_and(|last| now.saturating_duration_since(*last).as_secs() < ttl)
            });
            if all.len() >= 8192 {
                return Err(Failure::Unavailable);
            }
        }
        let q = all.entry(key).or_default();
        while q
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= window)
        {
            q.pop_front();
        }
        if q.len() >= max {
            let left = window.saturating_sub(now.saturating_duration_since(q[0]));
            return Err(Failure::Limited(
                left.as_secs().saturating_add(1).min(window.as_secs()),
            ));
        }
        q.push_back(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn resend_address_window() {
        let l = Limits::default();
        for _ in 0..5 {
            l.resend_address("A@example.invalid").unwrap();
        }
        assert!(matches!(
            l.resend_address("a@example.invalid"),
            Err(Failure::Limited(_))
        ));
        l.account("a@example.invalid").unwrap();
    }

    use super::*;
    #[test]
    fn windows_expire_independently() {
        let now = Instant::now();
        let limiter = Limits::default();
        let ip = IpAddr::from([127, 0, 0, 1]);
        for _ in 0..60 {
            limiter.take(Key::Register(ip), now).unwrap();
        }
        assert!(matches!(
            limiter.take(Key::Register(ip), now),
            Err(Failure::Limited(60))
        ));
        limiter
            .take(Key::Register(ip), now + Duration::from_secs(60))
            .unwrap();
        for _ in 0..5 {
            limiter.take(Key::Login(ip), now).unwrap();
        }
        assert!(matches!(
            limiter.take(Key::Login(ip), now),
            Err(Failure::Limited(900))
        ));
        limiter
            .take(Key::Login(ip), now + Duration::from_secs(900))
            .unwrap();
    }
}
