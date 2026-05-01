//! Toast notification system for transient user-facing messages.
//!
//! Toasts are pushed by background events (plugin reload, plugin error, …),
//! rendered in the bottom-right corner over any view, and auto-dismissed
//! after their TTL elapses.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Severity of a toast — drives its color/icon when rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastLevel {
    Info,
    Warn,
    Error,
}

/// A single transient message.
#[derive(Debug, Clone)]
pub struct Toast {
    pub level: ToastLevel,
    pub text: String,
    pub expires_at: Instant,
}

impl Toast {
    pub fn new(level: ToastLevel, text: impl Into<String>, ttl: Duration) -> Self {
        Self {
            level,
            text: text.into(),
            expires_at: Instant::now() + ttl,
        }
    }
}

/// Bounded FIFO queue of toasts.  Defaults: 5 slots, 5-second TTL.
#[derive(Debug, Clone)]
pub struct ToastQueue {
    items: VecDeque<Toast>,
    max: usize,
    ttl: Duration,
}

impl Default for ToastQueue {
    fn default() -> Self {
        Self::new(5, Duration::from_secs(5))
    }
}

impl ToastQueue {
    pub fn new(max: usize, ttl: Duration) -> Self {
        Self {
            items: VecDeque::with_capacity(max),
            max,
            ttl,
        }
    }

    /// Default TTL applied to toasts pushed via the convenience helpers.
    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    pub fn max(&self) -> usize {
        self.max
    }

    /// Push a toast with the queue's default TTL.
    pub fn push(&mut self, level: ToastLevel, text: impl Into<String>) {
        self.push_with_ttl(level, text, self.ttl);
    }

    pub fn push_with_ttl(&mut self, level: ToastLevel, text: impl Into<String>, ttl: Duration) {
        if self.items.len() == self.max {
            self.items.pop_front();
        }
        self.items.push_back(Toast::new(level, text, ttl));
    }

    /// Drop expired toasts; call on every UI tick.
    pub fn tick(&mut self) {
        let now = Instant::now();
        while let Some(front) = self.items.front() {
            if front.expires_at <= now {
                self.items.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Toast> {
        self.items.iter()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Test-only: drain all toasts (used to assert auto-dismiss behaviour).
    #[cfg(test)]
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_then_tick_keeps_unexpired() {
        let mut q = ToastQueue::new(5, Duration::from_secs(60));
        q.push(ToastLevel::Info, "hello");
        q.tick();
        assert_eq!(q.len(), 1);
    }

    #[test]
    fn push_evicts_oldest_when_full() {
        let mut q = ToastQueue::new(2, Duration::from_secs(60));
        q.push(ToastLevel::Info, "a");
        q.push(ToastLevel::Info, "b");
        q.push(ToastLevel::Info, "c");
        assert_eq!(q.len(), 2);
        let first = q.iter().next().unwrap();
        assert_eq!(first.text, "b");
    }

    #[test]
    fn tick_drops_expired() {
        let mut q = ToastQueue::new(5, Duration::from_millis(1));
        q.push_with_ttl(ToastLevel::Warn, "soon", Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(20));
        q.tick();
        assert!(q.is_empty());
    }
}
