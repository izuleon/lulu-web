//! In-memory login rate limiter: at most N failed logins per client IP per
//! window. A successful login clears the counter. Restarting the server
//! resets it, which is fine for a single-admin site.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Shared limiter, managed by Rocket.
pub struct LoginRateLimiter {
    max_attempts: u32,
    window: Duration,
    state: Mutex<HashMap<IpAddr, (u32, Instant)>>,
}

/// Bucket key. Requests without a known client IP (no `X-Real-IP` and no
/// socket address) share one bucket instead of being unlimited.
fn key(ip: Option<IpAddr>) -> IpAddr {
    ip.unwrap_or(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
}

impl LoginRateLimiter {
    /// `max_attempts` failures per `window`.
    pub fn new(max_attempts: u32, window: Duration) -> Self {
        LoginRateLimiter {
            max_attempts: max_attempts.max(1),
            window,
            state: Mutex::new(HashMap::new()),
        }
    }

    /// `true` if this client may try to log in now.
    pub fn check(&self, ip: Option<IpAddr>) -> bool {
        self.check_at(ip, Instant::now())
    }

    /// Records a failed attempt.
    pub fn record_failure(&self, ip: Option<IpAddr>) {
        self.record_failure_at(ip, Instant::now());
    }

    /// Clears the counter after a successful login.
    pub fn reset(&self, ip: Option<IpAddr>) {
        if let Ok(mut s) = self.state.lock() {
            s.remove(&key(ip));
        }
    }

    fn check_at(&self, ip: Option<IpAddr>, now: Instant) -> bool {
        let ip = key(ip);
        let Ok(mut s) = self.state.lock() else {
            return true;
        };
        // Opportunistic cleanup so the map cannot grow without bound.
        s.retain(|_, (_, start)| now.duration_since(*start) < self.window);
        match s.get(&ip) {
            Some((count, _)) => *count < self.max_attempts,
            None => true,
        }
    }

    fn record_failure_at(&self, ip: Option<IpAddr>, now: Instant) {
        let ip = key(ip);
        let Ok(mut s) = self.state.lock() else { return };
        let entry = s.entry(ip).or_insert((0, now));
        if now.duration_since(entry.1) >= self.window {
            *entry = (0, now);
        }
        entry.0 += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_max_failures_until_window_passes() {
        let rl = LoginRateLimiter::new(3, Duration::from_secs(60));
        let ip = Some(IpAddr::from([1, 2, 3, 4]));
        let t0 = Instant::now();
        for _ in 0..3 {
            assert!(rl.check_at(ip, t0));
            rl.record_failure_at(ip, t0);
        }
        assert!(!rl.check_at(ip, t0));
        assert!(
            rl.check_at(Some(IpAddr::from([5, 6, 7, 8])), t0),
            "other IPs unaffected"
        );
        assert!(rl.check_at(ip, t0 + Duration::from_secs(61)));
    }

    #[test]
    fn reset_clears() {
        let rl = LoginRateLimiter::new(1, Duration::from_secs(60));
        let ip = Some(IpAddr::from([1, 1, 1, 1]));
        rl.record_failure(ip);
        assert!(!rl.check(ip));
        rl.reset(ip);
        assert!(rl.check(ip));
    }
}
