//! Collect bounded selections from several hands before committing any movement.
use crate::decision_batch::{BatchError, DecisionBatch};

/// Game-owned storage and filtering for one selection procedure.
pub trait HandAccess {
    type Player: Copy + Eq;
    type Card: Clone + Eq;
    type Error;
    /// Read the current permitted selection domain.
    /// # Errors
    /// Propagates the game port's unavailable-hand or filtering error.
    fn candidates(&self, player: Self::Player) -> Result<Vec<Self::Card>, Self::Error>;
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandChoice<P, C> {
    pub player: P,
    pub chooser: P,
    pub candidates: Vec<C>,
    pub required: usize,
    pub minimum: usize,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionError<E> {
    Access(E),
    Answers(BatchError),
}

pub type HandBatch<P, C> = DecisionBatch<HandChoice<P, C>, Vec<C>>;
pub type SelectionResult<A> = Result<
    HandBatch<<A as HandAccess>::Player, <A as HandAccess>::Card>,
    SelectionError<<A as HandAccess>::Error>,
>;

/// Rebuild all nonempty choices in caller-supplied rule order. Retained answers
/// are an ordered prefix and no card is moved, revealed or otherwise mutated.
/// # Errors
/// Refuses storage errors, surplus answers, duplicates and out-of-domain cards.
pub fn collect<A: HandAccess>(
    access: &A,
    requests: &[(A::Player, A::Player, usize)],
    answers: &[Vec<A::Card>],
) -> SelectionResult<A> {
    collect_bounded(access, requests, answers, false)
}

/// Collect optional filtered discards, retaining even an empty domain so the
/// game can commit its private inspection before accepting a zero-card answer.
/// # Errors
/// Refuses storage errors and answers outside the inclusive bounds or domain.
pub fn collect_optional<A: HandAccess>(
    access: &A,
    requests: &[(A::Player, A::Player, usize)],
    answers: &[Vec<A::Card>],
) -> SelectionResult<A> {
    collect_bounded(access, requests, answers, true)
}

fn collect_bounded<A: HandAccess>(
    access: &A,
    requests: &[(A::Player, A::Player, usize)],
    answers: &[Vec<A::Card>],
    optional: bool,
) -> SelectionResult<A> {
    let mut choices = Vec::new();
    for &(player, chooser, count) in requests {
        let candidates = access.candidates(player).map_err(SelectionError::Access)?;
        let required = count.min(candidates.len());
        if optional || required > 0 {
            choices.push(HandChoice {
                player,
                chooser,
                candidates,
                required,
                minimum: if optional { 0 } else { required },
            });
        }
    }
    if answers.len() > choices.len() {
        return Err(SelectionError::Answers(BatchError::Shape));
    }
    let mut batch = DecisionBatch::new(choices);
    for (index, answer) in answers.iter().enumerate() {
        batch
            .answer(
                index,
                answer.clone(),
                |_| 0u8,
                |choice, cards| {
                    cards.len() >= choice.minimum
                        && cards.len() <= choice.required
                        && cards.iter().enumerate().all(|(i, card)| {
                            choice.candidates.contains(card) && !cards[..i].contains(card)
                        })
                },
            )
            .map_err(SelectionError::Answers)?;
    }
    Ok(batch)
}
