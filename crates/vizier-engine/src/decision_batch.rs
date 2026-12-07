//! Retained decisions for a simultaneous rule batch.
//!
//! Games supply choices, valid answers and APNAP ranks. Answers can arrive in
//! any order within one controller's group; a later group cannot answer until
//! every earlier group is complete. Recording answers never applies actions.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchError {
    Shape,
    Order,
    InvalidAnswer,
    UnknownChoice,
    AlreadyAnswered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionBatch<C, A> {
    choices: Vec<C>,
    answers: Vec<Option<A>>,
}
impl<C, A> DecisionBatch<C, A> {
    #[must_use]
    pub fn new(choices: Vec<C>) -> Self {
        let answers = std::iter::repeat_with(|| None)
            .take(choices.len())
            .collect();
        Self { choices, answers }
    }

    /// Restore storage before game-specific choice and authority admission.
    /// # Errors
    /// Refuses mismatched vectors instead of truncating their paired iteration.
    pub fn from_parts(choices: Vec<C>, answers: Vec<Option<A>>) -> Result<Self, BatchError> {
        if choices.len() != answers.len() {
            return Err(BatchError::Shape);
        }
        Ok(Self { choices, answers })
    }

    #[must_use]
    pub fn choices(&self) -> &[C] {
        &self.choices
    }

    #[must_use]
    pub fn answers(&self) -> &[Option<A>] {
        &self.answers
    }

    pub fn iter(&self) -> impl Iterator<Item = (&C, &Option<A>)> {
        self.choices.iter().zip(&self.answers)
    }

    pub fn pending(&self) -> impl Iterator<Item = &C> {
        self.iter()
            .filter_map(|(choice, answer)| answer.is_none().then_some(choice))
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.answers.iter().all(Option::is_some)
    }

    #[must_use]
    pub fn into_parts(self) -> (Vec<C>, Vec<Option<A>>) {
        (self.choices, self.answers)
    }

    /// Admit group order and retained answers against the game's current rules.
    /// The rank is the controller's position in the game's APNAP order, not the
    /// numeric identity of that controller or a substituted decision authority.
    /// # Errors
    /// Refuses reordered groups, answers across an unfinished earlier group,
    /// and answers the game no longer accepts.
    pub fn validate<R: Copy + Ord>(
        &self,
        mut rank: impl FnMut(&C) -> R,
        mut accepts: impl FnMut(&C, &A) -> bool,
    ) -> Result<(), BatchError> {
        let mut previous = None;
        let mut pending = None;
        for (choice, answer) in self.iter() {
            let current = rank(choice);
            if previous.is_some_and(|prior| prior > current)
                || answer.is_some() && pending.is_some_and(|prior| prior < current)
            {
                return Err(BatchError::Order);
            }
            if answer
                .as_ref()
                .is_some_and(|answer| !accepts(choice, answer))
            {
                return Err(BatchError::InvalidAnswer);
            }
            if answer.is_none() && pending.is_none() {
                pending = Some(current);
            }
            previous = Some(current);
        }
        Ok(())
    }

    /// Record one answer without applying any of the batch's rule actions.
    /// The caller separately checks that the submitting actor controls the
    /// selected decision. Rejection leaves every retained answer unchanged.
    /// # Errors
    /// Refuses invalid retained work, a missing/already-answered choice, an
    /// answer from a later group, or an answer rejected by the game.
    pub fn answer<R: Copy + Ord>(
        &mut self,
        index: usize,
        answer: A,
        mut rank: impl FnMut(&C) -> R,
        mut accepts: impl FnMut(&C, &A) -> bool,
    ) -> Result<(), BatchError> {
        self.validate(&mut rank, &mut accepts)?;
        let choice = self.choices.get(index).ok_or(BatchError::UnknownChoice)?;
        if self.answers[index].is_some() {
            return Err(BatchError::AlreadyAnswered);
        }
        let first = self.pending().next().ok_or(BatchError::AlreadyAnswered)?;
        if rank(choice) != rank(first) {
            return Err(BatchError::Order);
        }
        if !accepts(choice, &answer) {
            return Err(BatchError::InvalidAnswer);
        }
        self.answers[index] = Some(answer);
        Ok(())
    }
}
