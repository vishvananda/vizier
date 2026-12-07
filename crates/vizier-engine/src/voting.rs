//! Ordered, public ballots and their tally over game-owned alternatives.
//!
//! Games supply the electorate, eligible alternatives and any additional ballot
//! slots. Recording a vote applies no outcome. The complete tally can drive
//! either a strict winning branch or an action on every alternative tied for
//! the most votes. Identities, permissions and outcome effects stay game-owned.

use crate::decision_batch::{BatchError, DecisionBatch};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VotingError {
    DuplicateAlternative,
    DuplicateVoter,
    MissingStartingVoter,
    WrongVoter,
    Incomplete,
    EmptyDomainWithBallots,
    Batch(BatchError),
}

/// Rotate a stable electorate so that the designated voter acts first.
/// This is independent of numeric identity and of the active player's seat.
///
/// # Errors
/// Refuses a missing starting voter or a repeated electorate member. Extra
/// votes belong in the ballot schedule, not in the electorate.
pub fn starting_with<P: Clone + Eq>(voters: &[P], first: &P) -> Result<Vec<P>, VotingError> {
    if voters
        .iter()
        .enumerate()
        .any(|(index, voter)| voters[..index].contains(voter))
    {
        return Err(VotingError::DuplicateVoter);
    }
    let start = voters
        .iter()
        .position(|voter| voter == first)
        .ok_or(VotingError::MissingStartingVoter)?;
    Ok(voters[start..]
        .iter()
        .chain(&voters[..start])
        .cloned()
        .collect())
}

/// A retained ballot slot. Sequence supplies a strictly ordered batch rank,
/// including when a game gives one voter multiple successive votes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ballot<P> {
    voter: P,
    sequence: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voting<P, A> {
    alternatives: Vec<A>,
    batch: DecisionBatch<Ballot<P>, A>,
}

impl<P: Eq, A: Eq> Voting<P, A> {
    /// Open one ballot for each slot in the game's ordered schedule. Repeated
    /// voters represent extra votes; alternatives must be distinct. An empty
    /// domain completes immediately and produces no winners.
    ///
    /// # Errors
    /// Refuses duplicate alternatives before accepting any ballot.
    pub fn new(voters: Vec<P>, alternatives: Vec<A>) -> Result<Self, VotingError> {
        let voters = if alternatives.is_empty() {
            Vec::new()
        } else {
            voters
        };
        let answers = std::iter::repeat_with(|| None).take(voters.len()).collect();
        Self::from_parts(voters, alternatives, answers)
    }

    /// Restore retained ballots, checking membership and the answered prefix.
    /// Games must additionally admit the schedule and domain against their
    /// current rules, and bind the submitting actor to the next voter.
    ///
    /// # Errors
    /// Refuses duplicate alternatives, mismatched vectors, answers outside the
    /// domain, answers beyond a pending earlier ballot, and ballots with no
    /// eligible alternatives.
    pub fn from_parts(
        voters: Vec<P>,
        alternatives: Vec<A>,
        answers: Vec<Option<A>>,
    ) -> Result<Self, VotingError> {
        if alternatives
            .iter()
            .enumerate()
            .any(|(index, alternative)| alternatives[..index].contains(alternative))
        {
            return Err(VotingError::DuplicateAlternative);
        }
        if alternatives.is_empty() && !voters.is_empty() {
            return Err(VotingError::EmptyDomainWithBallots);
        }
        let ballots = voters
            .into_iter()
            .enumerate()
            .map(|(sequence, voter)| Ballot { voter, sequence })
            .collect();
        let batch = DecisionBatch::from_parts(ballots, answers).map_err(VotingError::Batch)?;
        batch
            .validate(
                |ballot| ballot.sequence,
                |_, answer| alternatives.contains(answer),
            )
            .map_err(VotingError::Batch)?;
        Ok(Self {
            alternatives,
            batch,
        })
    }

    #[must_use]
    pub fn alternatives(&self) -> &[A] {
        &self.alternatives
    }

    #[must_use]
    pub fn next_voter(&self) -> Option<&P> {
        self.batch.pending().next().map(|ballot| &ballot.voter)
    }

    /// Earlier answers are public to later voters; pending slots have no answer.
    pub fn ballots(&self) -> impl Iterator<Item = (&P, Option<&A>)> {
        self.batch
            .iter()
            .map(|(ballot, answer)| (&ballot.voter, answer.as_ref()))
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.batch.is_complete()
    }

    /// Record precisely the next ballot. A refusal leaves the retained vote
    /// history unchanged. The game owns decision-authority and revision checks.
    ///
    /// # Errors
    /// Refuses an out-of-order voter, a choice outside the domain, and another
    /// vote after all scheduled ballots have been answered.
    pub fn cast(&mut self, voter: &P, alternative: A) -> Result<(), VotingError> {
        let next = self
            .batch
            .pending()
            .next()
            .ok_or(VotingError::Batch(BatchError::AlreadyAnswered))?;
        if &next.voter != voter {
            return Err(VotingError::WrongVoter);
        }
        self.batch
            .answer(
                next.sequence,
                alternative,
                |ballot| ballot.sequence,
                |_, answer| self.alternatives.contains(answer),
            )
            .map_err(VotingError::Batch)
    }

    /// Count every alternative, preserving domain order, after voting ends.
    /// Zero-vote alternatives never become leaders, even with no ballots.
    ///
    /// # Errors
    /// Refuses to choose an outcome while a ballot remains pending.
    pub fn tally(&self) -> Result<VoteTally<'_, A>, VotingError> {
        if !self.is_complete() {
            return Err(VotingError::Incomplete);
        }
        let counts = self
            .alternatives
            .iter()
            .map(|alternative| {
                let count = self
                    .batch
                    .answers()
                    .iter()
                    .filter(|answer| answer.as_ref() == Some(alternative))
                    .count();
                (alternative, count)
            })
            .collect();
        Ok(VoteTally { counts })
    }

    /// The voters for one alternative, in ballot order, once every ballot is
    /// answered. Every ballot is retained, including repeated votes by the
    /// same voter and votes for an alternative that did not win the tally.
    /// Games can execute an outcome per ballot and bind it to that voter.
    ///
    /// # Errors
    /// Refuses to expose an outcome while any ballot remains unanswered.
    pub fn voters_for(&self, alternative: &A) -> Result<Vec<&P>, VotingError> {
        if !self.is_complete() {
            return Err(VotingError::Incomplete);
        }
        Ok(self
            .ballots()
            .filter_map(|(voter, answer)| (answer == Some(alternative)).then_some(voter))
            .collect())
    }

    #[must_use]
    pub fn into_parts(self) -> (Vec<P>, Vec<A>, Vec<Option<A>>) {
        let (ballots, answers) = self.batch.into_parts();
        (
            ballots.into_iter().map(|ballot| ballot.voter).collect(),
            self.alternatives,
            answers,
        )
    }
}

/// Derived, non-persisted counts. The retained ballots are the source of truth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoteTally<'a, A> {
    counts: Vec<(&'a A, usize)>,
}

impl<'a, A> VoteTally<'a, A> {
    #[must_use]
    pub fn counts(&self) -> &[(&'a A, usize)] {
        &self.counts
    }

    /// All positive-count leaders, including every tied alternative.
    pub fn leaders(&self) -> impl Iterator<Item = &'a A> + '_ {
        let maximum = self.counts.iter().map(|(_, count)| *count).max();
        self.counts.iter().filter_map(move |(alternative, count)| {
            (*count > 0 && Some(*count) == maximum).then_some(*alternative)
        })
    }

    /// A strict winner has more votes than every other alternative. This is
    /// a plurality, so it need not have more than half of all votes.
    #[must_use]
    pub fn strict_winner(&self) -> Option<&'a A> {
        let mut leaders = self.leaders();
        let first = leaders.next()?;
        leaders.next().is_none().then_some(first)
    }
}
