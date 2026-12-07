//! What a search node spends its time on, by what the search was doing.
//!
//! The spans say which functions a search's time goes to, and on a real
//! board the answer is flat: a transition, a projection and a key each take
//! a slice, because the search asks for many of each per node. What the
//! spans cannot say is *why* it asked: whether a transition enumerated a
//! child, completed an announcement, settled a stack to order the edges, or
//! took the edge the search chose. That is what decides which change saves
//! what, so the search names its activity here and the engine counts its
//! transitions, projections and keys under whichever activity is current.
//!
//! Time is exclusive: switching activity charges the time since the last
//! switch to the activity that is ending, so the activities add up to the
//! time spent inside a search. Without the `runtime-profiling` feature every
//! call here is empty and compiles away.

#[cfg(feature = "runtime-profiling")]
use std::cell::RefCell;
#[cfg(feature = "runtime-profiling")]
use std::collections::{BTreeMap, HashSet};

use vizier_core::Hash256;

/// The activity outside any search.
pub const OUTSIDE: &str = "outside";

#[cfg(feature = "runtime-profiling")]
#[derive(Default)]
struct Session {
    active: bool,
    current: Option<(&'static str, std::time::Instant)>,
    nanos: BTreeMap<&'static str, u64>,
    events: BTreeMap<(&'static str, &'static str), u64>,
    seen_in_game: HashSet<(&'static str, Hash256)>,
    seen_in_search: HashSet<(&'static str, Hash256)>,
}

#[cfg(feature = "runtime-profiling")]
impl Session {
    fn current(&self) -> &'static str {
        self.current.map_or(OUTSIDE, |(name, _)| name)
    }

    /// Charges the time since the last switch to the activity ending, and
    /// makes `next` current.
    fn switch(&mut self, next: &'static str) {
        let now = std::time::Instant::now();
        if let Some((name, since)) = self.current {
            let nanos = u64::try_from(now.duration_since(since).as_nanos()).unwrap_or(u64::MAX);
            *self.nanos.entry(name).or_default() += nanos;
        }
        self.current = Some((next, now));
    }
}

#[cfg(feature = "runtime-profiling")]
thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session::default());
}

/// What one session measured: exclusive nanoseconds per activity, and per
/// activity and event a count.
#[derive(Debug, Default, Clone)]
pub struct SearchProfile {
    pub nanos: Vec<(&'static str, u64)>,
    pub events: Vec<(&'static str, &'static str, u64)>,
}

impl SearchProfile {
    /// The count of `event` summed over every activity.
    #[must_use]
    pub fn total(&self, event: &str) -> u64 {
        self.events
            .iter()
            .filter(|(_, name, _)| *name == event)
            .map(|(_, _, count)| count)
            .sum()
    }

    /// The count of `event` under `activity`.
    #[must_use]
    pub fn count(&self, activity: &str, event: &str) -> u64 {
        self.events
            .iter()
            .filter(|(during, name, _)| *during == activity && *name == event)
            .map(|(_, _, count)| count)
            .sum()
    }
}

/// Starts a session on this thread, forgetting any before it.
pub fn begin() {
    #[cfg(feature = "runtime-profiling")]
    SESSION.with_borrow_mut(|session| {
        *session = Session {
            active: true,
            ..Session::default()
        };
        session.switch(OUTSIDE);
    });
}

/// Ends the session and returns what it measured; empty without the
/// profiling feature.
#[must_use]
pub fn finish() -> SearchProfile {
    #[cfg(feature = "runtime-profiling")]
    {
        SESSION.with_borrow_mut(|session| {
            session.switch(OUTSIDE);
            let session = std::mem::take(session);
            SearchProfile {
                nanos: session.nanos.into_iter().collect(),
                events: session
                    .events
                    .into_iter()
                    .map(|((activity, event), count)| (activity, event, count))
                    .collect(),
            }
        })
    }
    #[cfg(not(feature = "runtime-profiling"))]
    SearchProfile::default()
}

/// The search is doing `activity` until the guard drops, when the activity
/// before it resumes.
#[must_use]
pub struct Activity {
    #[cfg(feature = "runtime-profiling")]
    previous: Option<&'static str>,
}

/// Names what the search is doing from now until the guard drops.
#[inline]
pub fn activity(name: &'static str) -> Activity {
    #[cfg(feature = "runtime-profiling")]
    {
        let previous = SESSION.with_borrow_mut(|session| {
            session.active.then(|| {
                let previous = session.current();
                session.switch(name);
                previous
            })
        });
        Activity { previous }
    }
    #[cfg(not(feature = "runtime-profiling"))]
    {
        let _ = name;
        Activity {}
    }
}

impl Drop for Activity {
    #[inline]
    fn drop(&mut self) {
        #[cfg(feature = "runtime-profiling")]
        if let Some(previous) = self.previous {
            SESSION.with_borrow_mut(|session| session.switch(previous));
        }
    }
}

/// Counts `amount` of `event` under the current activity.
#[inline]
pub fn count_n(event: &'static str, amount: u64) {
    #[cfg(feature = "runtime-profiling")]
    SESSION.with_borrow_mut(|session| {
        if session.active {
            let activity = session.current();
            *session.events.entry((activity, event)).or_default() += amount;
        }
    });
    #[cfg(not(feature = "runtime-profiling"))]
    let _ = (event, amount);
}

/// Counts one `event` under the current activity.
#[inline]
pub fn count(event: &'static str) {
    count_n(event, 1);
}

/// A new search begins: positions it enumerates are new to it again.
#[inline]
pub fn begin_search() {
    #[cfg(feature = "runtime-profiling")]
    SESSION.with_borrow_mut(|session| session.seen_in_search.clear());
}

/// Counts work of kind `work` on what `key` names -- a position's
/// enumeration, its key, the edge from it a decision takes -- under
/// `repeated.0` when this search did the same work before and `repeated.1`
/// when this game did: work a cache of this search or of this game would
/// have read back instead.
#[inline]
pub fn repeated(work: &'static str, repeated: (&'static str, &'static str), key: Hash256) {
    #[cfg(feature = "runtime-profiling")]
    {
        let Some((in_search, in_game)) = SESSION.with_borrow_mut(|session| {
            session.active.then(|| {
                (
                    !session.seen_in_search.insert((work, key)),
                    !session.seen_in_game.insert((work, key)),
                )
            })
        }) else {
            return;
        };
        if in_search {
            count(repeated.0);
        }
        if in_game {
            count(repeated.1);
        }
    }
    #[cfg(not(feature = "runtime-profiling"))]
    let _ = (work, repeated, key);
}

/// Whether a session is counting, so a caller can skip work that only
/// feeds a counter.
#[inline]
#[must_use]
pub fn counting() -> bool {
    #[cfg(feature = "runtime-profiling")]
    {
        SESSION.with_borrow(|session| session.active)
    }
    #[cfg(not(feature = "runtime-profiling"))]
    false
}

#[cfg(all(test, feature = "runtime-profiling"))]
mod tests {
    use super::*;

    #[test]
    fn inactive_work_does_not_retain_keys_or_profile_events() {
        assert!(!counting());
        let guard = activity("inactive");
        for byte in 0..100 {
            repeated(
                "enumerate",
                ("search_repeat", "game_repeat"),
                Hash256([byte; 32]),
            );
        }
        drop(guard);
        SESSION.with_borrow(|session| {
            assert!(session.seen_in_search.is_empty());
            assert!(session.seen_in_game.is_empty());
            assert!(session.events.is_empty());
            assert!(session.nanos.is_empty());
            assert!(session.current.is_none());
        });
    }

    #[test]
    fn active_repetition_keeps_per_search_game_and_activity_counts() {
        let key = Hash256([42; 32]);
        begin();
        let guard = activity("enumerating");
        begin_search();
        repeated("enumerate", ("search_repeat", "game_repeat"), key);
        repeated("enumerate", ("search_repeat", "game_repeat"), key);
        begin_search();
        repeated("enumerate", ("search_repeat", "game_repeat"), key);
        // Different work at the same key must not count as a repetition.
        repeated("decision", ("search_repeat", "game_repeat"), key);
        drop(guard);
        let profile = finish();
        assert_eq!(profile.count("enumerating", "search_repeat"), 1);
        assert_eq!(profile.count("enumerating", "game_repeat"), 2);
        assert_eq!(profile.total("search_repeat"), 1);
        assert_eq!(profile.total("game_repeat"), 2);
        assert!(!counting());
        SESSION.with_borrow(|session| {
            assert!(session.seen_in_search.is_empty());
            assert!(session.seen_in_game.is_empty());
        });
    }
}
