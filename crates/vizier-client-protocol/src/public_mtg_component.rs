//! Distinct legacy host and recipient-scoped outside-game choice identities.
use super::{BTreeSet, FrameError, FrameErrorKind, bounded, invalid, mtg, required};

pub(super) fn validate_component_request(
    value: &mtg::ComponentSelectionRequest,
) -> Result<(), FrameError> {
    bounded(value.candidates.len(), "component_choice.candidates")?;
    if value.candidates.is_empty() {
        return invalid(
            FrameErrorKind::EmptyCollection,
            "component_choice.candidates",
        );
    }
    let mut components = BTreeSet::new();
    for candidate in &value.candidates {
        if candidate.choice_id != 0 {
            return invalid(
                FrameErrorKind::InvalidShape,
                "component_choice.candidate.choice_id",
            );
        }
        let component = required(
            candidate.component.as_ref(),
            "component_choice.candidate.component",
        )?
        .value;
        required(
            candidate.definition.as_ref(),
            "component_choice.candidate.definition",
        )?;
        if !components.insert(component) {
            return invalid(FrameErrorKind::DuplicateKey, "component_choice.candidates");
        }
    }
    Ok(())
}

pub(super) fn validate_recipient_component_request(
    value: &mtg::ComponentSelectionRequest,
) -> Result<(), FrameError> {
    bounded(value.candidates.len(), "component_choice.candidates")?;
    if value.candidates.is_empty() {
        return invalid(
            FrameErrorKind::EmptyCollection,
            "component_choice.candidates",
        );
    }
    for (index, candidate) in value.candidates.iter().enumerate() {
        if candidate.component.is_some()
            || usize::try_from(candidate.choice_id).ok() != Some(index + 1)
        {
            return invalid(
                FrameErrorKind::InvalidShape,
                "component_choice.candidate.identity",
            );
        }
        required(
            candidate.definition.as_ref(),
            "component_choice.candidate.definition",
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_profile_refuses_the_other_identity_domain() {
        let mut request = mtg::ComponentSelectionRequest {
            candidates: vec![mtg::OutsideGameCardCandidate {
                component: None,
                choice_id: 1,
                definition: Some(mtg::CardDefinitionId { value: 0 }),
            }],
        };
        validate_recipient_component_request(&request).unwrap();
        assert!(validate_component_request(&request).is_err());
        request.candidates[0].component = Some(mtg::CardComponentId { value: 6 });
        assert!(validate_recipient_component_request(&request).is_err());
        request.candidates[0].choice_id = 0;
        validate_component_request(&request).unwrap();
        assert!(validate_recipient_component_request(&request).is_err());
    }

    #[test]
    fn scoped_choices_require_dense_ordinals_and_definitions() {
        let candidate = mtg::OutsideGameCardCandidate {
            component: None,
            choice_id: 1,
            definition: Some(mtg::CardDefinitionId { value: 0 }),
        };
        for id in [0, 2, u32::MAX] {
            let mut bad = candidate;
            bad.choice_id = id;
            assert!(
                validate_recipient_component_request(&mtg::ComponentSelectionRequest {
                    candidates: vec![bad]
                })
                .is_err()
            );
        }
        let mut bad = candidate;
        bad.definition = None;
        assert!(
            validate_recipient_component_request(&mtg::ComponentSelectionRequest {
                candidates: vec![bad]
            })
            .is_err()
        );
        assert!(
            validate_recipient_component_request(&mtg::ComponentSelectionRequest {
                candidates: vec![candidate, candidate]
            })
            .is_err()
        );
        assert!(
            validate_recipient_component_request(&mtg::ComponentSelectionRequest::default())
                .is_err()
        );
    }
}
