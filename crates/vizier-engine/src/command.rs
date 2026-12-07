//! Recorded command and continuation identity, extracted from Magic's engine.
//! Games retain admission, metadata, outcome, storage and retention policy.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredOutcome<M, C, O> {
    pub meta: M,
    pub command: C,
    pub resumes: Vec<StoredResume<M, C>>,
    pub outcome: O,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredResume<M, C> {
    pub meta: M,
    pub command: C,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayloadMismatch;

impl<M: PartialEq, C: PartialEq, O> StoredOutcome<M, C, O> {
    /// Return the original outcome only for the exact original request.
    /// # Errors
    /// Refuses reuse of a command identity with different metadata or payload.
    pub fn replay(&self, meta: &M, command: &C) -> Result<&O, PayloadMismatch> {
        if self.meta == *meta && self.command == *command {
            Ok(&self.outcome)
        } else {
            Err(PayloadMismatch)
        }
    }
    pub fn record_resume(&mut self, meta: M, command: C) {
        self.resumes.push(StoredResume { meta, command });
    }
}
impl<M: Copy + PartialEq, C: PartialEq, O> StoredOutcome<M, C, O> {
    #[must_use]
    pub fn has_resume(&self, meta: M, command: &C) -> bool {
        self.resumes
            .iter()
            .any(|resume| resume.meta == meta && resume.command == *command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retries_require_complete_identity_and_keep_original_outcomes() {
        let mut stored = StoredOutcome {
            meta: (1, 2, 3),
            command: vec![4],
            resumes: vec![],
            outcome: 5,
        };
        assert_eq!(stored.replay(&(1, 2, 3), &vec![4]), Ok(&5));
        assert_eq!(stored.replay(&(1, 2, 4), &vec![4]), Err(PayloadMismatch));
        assert_eq!(stored.replay(&(1, 2, 3), &vec![6]), Err(PayloadMismatch));
        stored.record_resume((7, 8, 9), vec![10]);
        assert!(stored.has_resume((7, 8, 9), &vec![10]));
        assert!(!stored.has_resume((7, 8, 9), &vec![11]));
        assert!(!stored.has_resume((7, 8, 10), &vec![10]));
        assert_eq!(stored.replay(&(7, 8, 9), &vec![10]), Err(PayloadMismatch));
    }
}
