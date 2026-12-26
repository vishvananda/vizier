//! Fixed production decision vocabularies. No card text or local offer IDs.
use super::{BoundedDecisionChoices, DecisionEnumerationError, MAX_ENUMERATED_DECISION_CHOICES};
use crate::state::{Color, TextWordSubstitution};
use vizier_content_magic::{BasicLandType, TextWordDomain};

fn prefix<T>(
    mut choices: Vec<T>,
    limit: usize,
) -> Result<BoundedDecisionChoices<T>, DecisionEnumerationError> {
    if limit > MAX_ENUMERATED_DECISION_CHOICES {
        return Err(DecisionEnumerationError::Limit);
    }
    let complete = choices.len() <= limit;
    choices.truncate(limit);
    Ok(BoundedDecisionChoices { choices, complete })
}

fn land_types(
    options: &[BasicLandType],
    limit: usize,
) -> Result<BoundedDecisionChoices<BasicLandType>, DecisionEnumerationError> {
    if options.len() > BasicLandType::ALL.len() || limit > MAX_ENUMERATED_DECISION_CHOICES {
        return Err(DecisionEnumerationError::Limit);
    }
    if options.is_empty() {
        return Err(DecisionEnumerationError::InvalidRequest);
    }
    let mut options = options.to_vec();
    options.sort();
    if options.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(DecisionEnumerationError::InvalidRequest);
    }
    prefix(options, limit)
}

fn substitutions(
    domain: TextWordDomain,
    limit: usize,
) -> Result<BoundedDecisionChoices<TextWordSubstitution>, DecisionEnumerationError> {
    if limit > MAX_ENUMERATED_DECISION_CHOICES {
        return Err(DecisionEnumerationError::Limit);
    }
    let mut choices = Vec::new();
    let (lands, colors) = match domain {
        TextWordDomain::BasicLandType => (true, false),
        TextWordDomain::Color => (false, true),
        TextWordDomain::ColorOrBasicLandType => (true, true),
    };
    if lands {
        for from in BasicLandType::ALL {
            for to in BasicLandType::ALL {
                let choice = TextWordSubstitution::BasicLandType { from, to };
                if choice.has_distinct_words() {
                    choices.push(choice);
                }
            }
        }
    }
    if colors {
        for from in Color::ALL {
            for to in Color::ALL {
                let choice = TextWordSubstitution::Color { from, to };
                if choice.has_distinct_words() {
                    choices.push(choice);
                }
            }
        }
    }
    prefix(choices, limit)
}

macro_rules! scalar_request {
    ($request:ty, $value:ty, $body:expr) => {
        impl $request {
            /// Enumerate this request's value domain. Cancellation is separate.
            /// # Errors
            /// Rejects excessive limits or malformed offered values.
            pub fn bounded_values(
                &self,
                limit: usize,
            ) -> Result<BoundedDecisionChoices<$value>, DecisionEnumerationError> {
                ($body)(self, limit)
            }
        }
    };
}
scalar_request!(
    super::PendingTapStateDecision,
    bool,
    |_: &super::PendingTapStateDecision, limit| prefix(vec![false, true], limit)
);
scalar_request!(
    super::VisibleTapStateDecision,
    bool,
    |_: &super::VisibleTapStateDecision, limit| prefix(vec![false, true], limit)
);
scalar_request!(
    super::PendingBasicLandTypeDecision,
    BasicLandType,
    |request: &super::PendingBasicLandTypeDecision, limit| prefix(
        request.options().collect(),
        limit
    )
);
scalar_request!(
    super::VisibleBasicLandTypeDecision,
    BasicLandType,
    |request: &super::VisibleBasicLandTypeDecision, limit| land_types(&request.options, limit)
);
scalar_request!(
    super::PendingTextWordDecision,
    TextWordSubstitution,
    |request: &super::PendingTextWordDecision, limit| substitutions(request.domain, limit)
);
scalar_request!(
    super::VisibleTextWordDecision,
    TextWordSubstitution,
    |request: &super::VisibleTextWordDecision, limit| substitutions(request.domain, limit)
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_domains_are_complete_distinct_and_bounded() {
        for domain in [TextWordDomain::BasicLandType, TextWordDomain::Color] {
            let all = substitutions(domain, 1024).unwrap();
            assert!(all.complete);
            assert_eq!(all.choices.len(), 20);
            assert_eq!(
                all.choices
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                20
            );
            assert!(
                all.choices
                    .iter()
                    .all(|value| value.domain() == domain && value.has_distinct_words())
            );
            for limit in 0..=21 {
                let values = substitutions(domain, limit).unwrap();
                assert_eq!(values.choices, all.choices[..limit.min(20)]);
                assert_eq!(values.complete, limit >= 20);
            }
            assert_eq!(
                substitutions(domain, 1025),
                Err(DecisionEnumerationError::Limit)
            );
        }
        let mut reversed = BasicLandType::ALL;
        reversed.reverse();
        for limit in 0..=6 {
            assert_eq!(
                land_types(&reversed, limit),
                land_types(&BasicLandType::ALL, limit)
            );
        }
        assert_eq!(
            land_types(&[BasicLandType::Plains; 2], 0),
            Err(DecisionEnumerationError::InvalidRequest)
        );
        assert_eq!(
            land_types(&[BasicLandType::Plains; 6], 0),
            Err(DecisionEnumerationError::Limit)
        );
    }
}
