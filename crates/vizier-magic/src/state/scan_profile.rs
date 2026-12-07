//! Opt-in traversal counts, not timing evidence. No state is stored in a match.
//! Rows are counted at the instrumented adapter, before its caller's filters.
//! Directory rows exclude vacant arena slots; slot traversals count them.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::Location;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Match,
    Game(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rows {
    Entity,
    Directory,
    Slot,
    Record,
    Instance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Site {
    pub file: &'static str,
    pub line: u32,
    pub column: u32,
    /// Diagnostic type/family name; never used for rules dispatch.
    pub family: &'static str,
    pub scope: Scope,
    pub rows: Rows,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub invocations: u64,
    pub rows_visited: u64,
    /// Iterators that returned None at least once; an early exit need not do so.
    pub end_observed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Record {
    pub site: Site,
    pub counts: Counts,
}

struct Session {
    id: u64,
    sites: BTreeMap<Site, Counts>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Session>> = const { RefCell::new(None) };
}

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

/// Starts an independent, thread-local traversal session.
///
/// # Panics
/// Panics on a nested session or exhausted session identities.
pub fn begin() {
    ACTIVE.with_borrow_mut(|active| {
        assert!(active.is_none(), "scan session is already active");
        let id = NEXT_SESSION
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .expect("scan session identity");
        *active = Some(Session {
            id,
            sites: BTreeMap::new(),
        });
    });
}

/// Stops counting. Iterators that outlive this session cannot enter another one.
///
/// # Panics
/// Panics if this thread has no active traversal session.
#[must_use]
pub fn finish() -> Vec<Record> {
    ACTIVE.with_borrow_mut(|active| {
        active
            .take()
            .expect("scan session is not active")
            .sites
            .into_iter()
            .map(|(site, counts)| Record { site, counts })
            .collect()
    })
}

#[derive(Clone, Copy)]
struct Token {
    session: u64,
    site: Site,
}

pub(crate) struct Tracked<I> {
    inner: I,
    token: Option<Token>,
    end_observed: bool,
}

#[track_caller]
pub(crate) fn track<I: Iterator>(
    inner: I,
    family: &'static str,
    scope: Scope,
    rows: Rows,
) -> Tracked<I> {
    let caller = Location::caller();
    let site = Site {
        file: caller.file(),
        line: caller.line(),
        column: caller.column(),
        family,
        scope,
        rows,
    };
    let token = ACTIVE.with_borrow_mut(|active| {
        let active = active.as_mut()?;
        active.sites.entry(site).or_default().invocations += 1;
        Some(Token {
            session: active.id,
            site,
        })
    });
    Tracked {
        inner,
        token,
        end_observed: false,
    }
}

impl<I> Tracked<I> {
    fn visited(&mut self, present: bool) {
        let Some(token) = self.token else { return };
        let end = !present && !self.end_observed;
        self.end_observed |= !present;
        ACTIVE.with_borrow_mut(|active| {
            if let Some(active) = active.as_mut().filter(|active| active.id == token.session) {
                let counts = active.sites.get_mut(&token.site).expect("registered scan");
                counts.rows_visited += u64::from(present);
                counts.end_observed += u64::from(end);
            }
        });
    }
}

impl<I: Iterator> Iterator for Tracked<I> {
    type Item = I::Item;

    fn next(&mut self) -> Option<Self::Item> {
        let next = self.inner.next();
        self.visited(next.is_some());
        next
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<I: DoubleEndedIterator> DoubleEndedIterator for Tracked<I> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let next = self.inner.next_back();
        self.visited(next.is_some());
        next
    }
}

impl<I: ExactSizeIterator> ExactSizeIterator for Tracked<I> {}
impl<I: std::iter::FusedIterator> std::iter::FusedIterator for Tracked<I> {}

#[cfg(test)]
#[path = "scan_profile_tests.rs"]
mod tests;
