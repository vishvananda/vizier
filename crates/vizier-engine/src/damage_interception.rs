//! Repeated replacement/prevention selection over a game-owned damage proposal.
//!
//! The game supplies eligibility, effect equivalence, authority and application.
//! The driver groups candidates, requests affected-player choices in APNAP order,
//! applies one effect, records consumption and rederives eligibility. It never
//! commits damage. Retained proposals, answer cursors and rollback stay with the
//! enclosing transaction, so games can preserve their existing wire formats.

use std::collections::{BTreeMap, BTreeSet};

pub trait Rules {
    type Candidate;
    type Key: Copy + Ord;
    type Affected: Copy + Ord;
    type Priority: Ord;
    type Player: Eq;
    type Error;

    /// # Errors
    /// Reports invalid proposal state or a failed eligibility query.
    fn candidates(&mut self) -> Result<Vec<Self::Candidate>, Self::Error>;
    fn key(candidate: &Self::Candidate) -> Self::Key;
    fn affected(candidate: &Self::Candidate) -> Self::Affected;
    fn priority(candidate: &Self::Candidate) -> Self::Priority;
    fn players(&self) -> Vec<Self::Player>;
    fn chooser(
        &self,
        affected: Self::Affected,
        candidates: &[&Self::Candidate],
    ) -> Option<Self::Player>;
    fn choice_order(&self, _affected: Self::Affected, _candidates: &[&Self::Candidate]) -> u64 {
        0
    }
    fn equivalent(&self, left: &Self::Candidate, right: &Self::Candidate) -> bool;
    fn consumed(&self) -> &BTreeSet<Self::Key>;
    fn consumed_mut(&mut self) -> &mut BTreeSet<Self::Key>;

    /// Return a retained answer, or `None` to suspend before this application.
    /// Speculative callers may record a request and supply a provisional answer;
    /// their outer transaction must discard all speculative mutations.
    /// # Errors
    /// Reports an invalid answer cursor or request construction failure.
    fn choose(
        &mut self,
        _affected: Self::Affected,
        _candidates: &[&Self::Candidate],
    ) -> Result<Option<Self::Key>, Self::Error> {
        Ok(None)
    }

    /// Apply to the proposal, retaining consequences for later materialization.
    /// # Errors
    /// The enclosing transaction must roll back a failed application.
    fn apply(&mut self, candidate: &Self::Candidate) -> Result<(), Self::Error>;
    fn invalid_choice(&self) -> Self::Error;
}

/// Candidates retain their original order for game-owned decision rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice<A, C> {
    pub affected: A,
    pub candidates: Vec<C>,
}

pub type Pending<R> = Option<Choice<<R as Rules>::Affected, <R as Rules>::Candidate>>;

/// Run until there are no applicable effects or an unanswered choice is reached.
/// Equivalent candidates require no choice and use priority then stable identity.
/// Unknown authorities are skipped, matching the supplied authority policy.
///
/// # Errors
/// Propagates hook failures; rejects answers outside the selected affected group
/// and a hook that reoffers a consumed identity. No application follows a refusal.
pub fn advance<R: Rules>(rules: &mut R) -> Result<Pending<R>, R::Error> {
    advance_with(rules, R::choose)
}

/// Resume a whole proposal using the retained prefix of affected-player answers.
/// Already-applied answers must name consumed effects. New answers are consumed
/// only for ambiguous groups, and completion refuses unused trailing answers.
/// `applied` is advanced only after a successful pass; proposal rollback remains
/// the enclosing transaction's responsibility.
///
/// # Errors
/// Refuses an invalid applied prefix, foreign/stale answers, or hook failures.
pub fn resume<R: Rules>(
    rules: &mut R,
    answers: &[R::Key],
    applied: &mut u32,
) -> Result<Pending<R>, R::Error> {
    let mut index = usize::try_from(*applied).map_err(|_| rules.invalid_choice())?;
    if index > answers.len()
        || answers[..index]
            .iter()
            .any(|answer| !rules.consumed().contains(answer))
    {
        return Err(rules.invalid_choice());
    }
    let pending = advance_with(rules, |_, _, _| {
        let answer = answers.get(index).copied();
        if answer.is_some() {
            index += 1;
        }
        Ok(answer)
    })?;
    if pending.is_none() && index != answers.len() {
        return Err(rules.invalid_choice());
    }
    *applied = u32::try_from(index).map_err(|_| rules.invalid_choice())?;
    Ok(pending)
}

fn advance_with<R: Rules>(
    rules: &mut R,
    mut choose: impl FnMut(&mut R, R::Affected, &[&R::Candidate]) -> Result<Option<R::Key>, R::Error>,
) -> Result<Pending<R>, R::Error> {
    loop {
        let candidates = rules.candidates()?;
        if candidates.is_empty() {
            return Ok(None);
        }
        if candidates
            .iter()
            .any(|c| rules.consumed().contains(&R::key(c)))
        {
            return Err(rules.invalid_choice());
        }
        let mut grouped = BTreeMap::<R::Affected, Vec<&R::Candidate>>::new();
        for candidate in &candidates {
            grouped
                .entry(R::affected(candidate))
                .or_default()
                .push(candidate);
        }
        let ambiguous = crate::prevention::first_affected(
            &rules.players(),
            &grouped,
            |group| group[1..].iter().any(|c| !rules.equivalent(group[0], c)),
            |affected, group| rules.chooser(*affected, group),
            |affected, group| rules.choice_order(*affected, group),
        );
        let selected = if let Some((&affected, group)) = ambiguous {
            let Some(answer) = choose(rules, affected, group)? else {
                return Ok(Some(Choice {
                    affected,
                    candidates: candidates
                        .into_iter()
                        .filter(|c| R::affected(c) == affected)
                        .collect(),
                }));
            };
            group
                .iter()
                .copied()
                .find(|c| R::key(c) == answer)
                .ok_or_else(|| rules.invalid_choice())?
        } else {
            candidates
                .iter()
                .min_by_key(|c| (R::priority(c), R::key(c)))
                .ok_or_else(|| rules.invalid_choice())?
        };
        rules.apply(selected)?;
        rules.consumed_mut().insert(R::key(selected));
    }
}

#[cfg(test)]
#[path = "damage_interception_tests.rs"]
mod tests;
