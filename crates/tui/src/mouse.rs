//! Mouse hit-test dispatcher.
//!
//! Each render pass clears `AppState.hit_regions` and re-registers
//! [`HitRegion`]s for interactive elements (tabs, zones, alert rows,
//! chat scrollback, chat links). Mouse events are then resolved
//! against those regions by [`MouseDispatcher`] into [`Action`]s.
//!
//! The geometry is computed by callers (the views) — this module only
//! does point-in-rect tests against a registered list. We do **not**
//! depend on the `Zone*` widgets directly; they pass their `Rect` in.
//!
//! Design notes (see `docs/ARCHITECTURE.md` → "Hit-region pattern"):
//! - Hit regions are last-write-wins for overlapping rects, with the
//!   most recently registered region taking priority. This lets
//!   overlays (chat links rendered on top of a scrollback area) win
//!   over the underlying region without any z-order bookkeeping.
//! - `Shift+Drag` is intentionally **not** consumed: terminals use it
//!   for native text-selection even with mouse capture enabled.
//! - Keyboard remains the primary input — mouse is purely additive.
//!
//! See `crates/tui/tests/mouse.rs` for behavioural coverage.
//!
//! T28 (Wave 4) — companion to T27 (`keymap.rs`).
use crate::keymap::Action;
use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

/// Logical zone identifier — used by [`HitTarget::Zone`] to translate
/// a click on Zone A/B/C into a focus action.
///
/// Kept small and self-contained so neither the Zone widgets nor the
/// dashboard model need to import the mouse module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ZoneId {
    A,
    B,
    C,
}

/// A logical target a mouse event can resolve to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitTarget {
    /// Project-tab strip; payload is the tab index.
    Tab(usize),
    /// Dashboard zone (A / B / C).
    Zone(ZoneId),
    /// Alerts view: row index in the visible alert list.
    AlertRow(usize),
    /// Filter chip by index
    FilterChip(u8),
    /// Clickable URL inside chat scrollback.
    ChatLink(String),
    /// Background of the chat scrollback area — used to translate
    /// scroll-wheel events while keeping `ChatLink` overlays on top.
    ChatScrollback,
}

/// A registered interactive region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HitRegion {
    pub rect: Rect,
    pub target: HitTarget,
}

impl HitRegion {
    pub const fn new(rect: Rect, target: HitTarget) -> Self {
        Self { rect, target }
    }

    /// Inclusive-exclusive point-in-rect test, matching ratatui semantics.
    #[inline]
    pub fn contains(&self, col: u16, row: u16) -> bool {
        let r = self.rect;
        col >= r.x
            && col < r.x.saturating_add(r.width)
            && row >= r.y
            && row < r.y.saturating_add(r.height)
    }
}

/// Maps `MouseEvent`s against a list of [`HitRegion`]s into [`Action`]s.
///
/// Stateless — the caller (`AppState`) owns the regions vector and
/// rebuilds it each render pass.
#[derive(Debug, Default, Clone, Copy)]
pub struct MouseDispatcher;

/// Side-effect of dispatching a mouse event.
///
/// Most events translate to an [`Action`] (consumed by the standard
/// MVU update loop). [`OpenUrl`] is broken out so the caller can stash
/// it into `AppState.pending_open_url` and let the runtime decide when
/// to call `open::that` (kept off the render thread).
///
/// [`OpenUrl`]: MouseOutcome::OpenUrl
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MouseOutcome {
    Action(Action),
    OpenUrl(String),
}

impl MouseDispatcher {
    pub const fn new() -> Self {
        Self
    }

    /// Resolve a mouse event against the supplied hit regions.
    ///
    /// Returns `None` for:
    /// - clicks/scrolls with no matching region,
    /// - shift-drag (preserved for terminal text-selection),
    /// - mouse-move without a button (not actionable yet).
    pub fn dispatch(&self, event: MouseEvent, regions: &[HitRegion]) -> Option<MouseOutcome> {
        // Preserve native terminal text-selection: never consume Shift+anything.
        if event.modifiers.contains(KeyModifiers::SHIFT) {
            return None;
        }

        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let region = find_region(regions, event.column, event.row)?;
                Some(target_to_outcome_click(&region.target))
            }
            MouseEventKind::ScrollUp => {
                find_region(regions, event.column, event.row)?;
                Some(MouseOutcome::Action(Action::ScrollUp))
            }
            MouseEventKind::ScrollDown => {
                find_region(regions, event.column, event.row)?;
                Some(MouseOutcome::Action(Action::ScrollDown))
            }
            _ => None,
        }
    }
}

fn target_to_outcome_click(target: &HitTarget) -> MouseOutcome {
    match target {
        HitTarget::Tab(idx) => {
            let _ = idx;
            MouseOutcome::Action(Action::NextProject)
        }
        HitTarget::Zone(_) => MouseOutcome::Action(Action::FocusNext),
        HitTarget::AlertRow(_) => MouseOutcome::Action(Action::Drill),
        HitTarget::FilterChip(idx) => MouseOutcome::Action(Action::FilterChip(*idx)),
        HitTarget::ChatLink(url) => MouseOutcome::OpenUrl(url.clone()),
        HitTarget::ChatScrollback => MouseOutcome::Action(Action::ScrollDown),
    }
}

/// Last-match-wins lookup so overlays registered later (e.g. chat links
/// painted over a `ChatScrollback` background) take precedence.
fn find_region(regions: &[HitRegion], col: u16, row: u16) -> Option<&HitRegion> {
    regions.iter().rev().find(|r| r.contains(col, row))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: MouseEventKind, col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column: col,
            row,
            modifiers: KeyModifiers::empty(),
        }
    }

    #[test]
    fn contains_basic_rect() {
        let r = HitRegion::new(Rect::new(2, 3, 5, 4), HitTarget::Tab(0));
        assert!(r.contains(2, 3));
        assert!(r.contains(6, 6));
        assert!(!r.contains(7, 6));
        assert!(!r.contains(6, 7));
        assert!(!r.contains(1, 3));
    }

    #[test]
    fn shift_drag_is_not_consumed() {
        let regions = vec![HitRegion::new(Rect::new(0, 0, 10, 10), HitTarget::Tab(0))];
        let mut e = ev(MouseEventKind::Down(MouseButton::Left), 1, 1);
        e.modifiers = KeyModifiers::SHIFT;
        assert_eq!(MouseDispatcher::new().dispatch(e, &regions), None);
    }
}
