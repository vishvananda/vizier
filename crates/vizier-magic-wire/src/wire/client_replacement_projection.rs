use std::collections::BTreeSet;

use vizier_core::{DecisionId, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{
    WireError, decode_card_id, decode_component_id, decode_object_group_choice_kind, decode_player,
    decode_replacement_choice_kind, encode_card_id, encode_component_id,
    encode_object_group_choice_kind, encode_player, encode_replacement_choice_kind, required,
};
use crate::{
    VisibleComponentCandidate, VisibleComponentDecision, VisibleComponentId,
    VisibleDiscardPlacementDecision, VisibleObjectGroupDecision, VisibleReplacementDecision,
    VisibleReplacementOption,
};

pub(super) fn encode_replacement_decision(
    value: &VisibleReplacementDecision,
) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::Replacement(
            wire::ReplacementSelectionRequest {
                options: value
                    .options
                    .iter()
                    .map(|option| wire::ReplacementOption {
                        option_id: option.id,
                        kind: encode_replacement_choice_kind(option.kind),
                        source: option.source.map(|value| core::ViewHandle { value }),
                        source_definition: option.source_definition.map(encode_card_id),
                    })
                    .collect(),
            },
        )),
    }
}

pub(super) fn encode_object_group_decision(
    value: &VisibleObjectGroupDecision,
) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::ObjectGroup(
            wire::ObjectGroupSelectionRequest {
                kind: encode_object_group_choice_kind(value.kind),
                minimum: value.minimum,
                maximum: value.maximum,
                ordered: value.ordered,
                mulligan_again_available: value.mulligan_again_available,
                candidates: value
                    .candidates
                    .iter()
                    .map(|value| core::ViewHandle { value: *value })
                    .collect(),
                prior_selections: value
                    .prior_selections
                    .iter()
                    .map(|selection| wire::PublicObjectGroupSelection {
                        player: Some(encode_player(selection.player)),
                        objects: selection
                            .objects
                            .iter()
                            .map(|value| core::ViewHandle { value: *value })
                            .collect(),
                    })
                    .collect(),
            },
        )),
    }
}

pub(super) fn encode_discard_placement_decision(
    value: &VisibleDiscardPlacementDecision,
) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::DiscardPlacement(
            wire::DiscardPlacementSelectionRequest {
                cards: value
                    .cards
                    .iter()
                    .map(|value| core::ViewHandle { value: *value })
                    .collect(),
            },
        )),
    }
}

pub(super) fn encode_component_decision(value: &VisibleComponentDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::Component(
            wire::ComponentSelectionRequest {
                candidates: value
                    .candidates
                    .iter()
                    .map(|candidate| {
                        let (component, choice_id) = match candidate.component {
                            VisibleComponentId::Host(component) => {
                                (Some(encode_component_id(component)), 0)
                            }
                            VisibleComponentId::Recipient(id) => (None, id),
                        };
                        wire::OutsideGameCardCandidate {
                            component,
                            definition: Some(encode_card_id(candidate.definition)),
                            choice_id,
                        }
                    })
                    .collect(),
            },
        )),
    }
}

pub(super) fn decode_replacement_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleReplacementDecision, WireError> {
    let wire::typed_decision::Request::Replacement(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    if choice.options.is_empty() {
        return Err(WireError::new(
            super::WireErrorKind::EmptyCollection,
            "replacement.options",
        ));
    }
    let mut ids = BTreeSet::new();
    let options = choice
        .options
        .into_iter()
        .map(|option| {
            if option.option_id == 0 || !ids.insert(option.option_id) {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDecision,
                    "replacement.option_id",
                ));
            }
            let kind = decode_replacement_choice_kind(option.kind, "replacement.kind")?;
            if option.source_definition.is_some() && !kind.requires_destruction_effect() {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDecision,
                    "replacement.source_definition",
                ));
            }
            Ok(VisibleReplacementOption {
                id: option.option_id,
                kind,
                source: option.source.map(|source| source.value),
                source_definition: option
                    .source_definition
                    .map(|source| decode_card_id(Some(source), "replacement.source_definition"))
                    .transpose()?,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    Ok(VisibleReplacementDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        options,
    })
}

pub(super) fn decode_object_group_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleObjectGroupDecision, WireError> {
    let wire::typed_decision::Request::ObjectGroup(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    if choice.minimum > choice.maximum || choice.maximum as usize > choice.candidates.len() {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "object_group.range",
        ));
    }
    if choice.mulligan_again_available.is_some()
        && choice.kind != wire::ObjectGroupChoiceKind::OpeningHandBottom as i32
    {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "object_group.mulligan_again_available",
        ));
    }
    let mut candidates = BTreeSet::new();
    if choice
        .candidates
        .iter()
        .any(|candidate| !candidates.insert(candidate.value))
    {
        return Err(WireError::new(
            super::WireErrorKind::DuplicateKey,
            "object_group.candidates",
        ));
    }
    let mut selected_objects = BTreeSet::new();
    let prior_selections = choice
        .prior_selections
        .into_iter()
        .map(|selection| {
            if selection.objects.is_empty()
                || selection
                    .objects
                    .iter()
                    .any(|object| !selected_objects.insert(object.value))
            {
                return Err(WireError::new(
                    super::WireErrorKind::DuplicateKey,
                    "object_group.prior_selections",
                ));
            }
            Ok(crate::VisibleObjectGroupSelection {
                player: decode_player(required(
                    selection.player,
                    "object_group.prior_selections.player",
                )?),
                objects: selection
                    .objects
                    .into_iter()
                    .map(|object| object.value)
                    .collect(),
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    Ok(VisibleObjectGroupDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        kind: decode_object_group_choice_kind(choice.kind, "object_group.kind")?,
        minimum: choice.minimum,
        maximum: choice.maximum,
        ordered: choice.ordered,
        mulligan_again_available: choice.mulligan_again_available,
        candidates: choice
            .candidates
            .into_iter()
            .map(|candidate| candidate.value)
            .collect(),
        prior_selections,
    })
}

pub(super) fn decode_discard_placement_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleDiscardPlacementDecision, WireError> {
    let wire::typed_decision::Request::DiscardPlacement(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    if choice.cards.is_empty() {
        return Err(WireError::new(
            super::WireErrorKind::EmptyCollection,
            "discard_placement.cards",
        ));
    }
    let mut cards = BTreeSet::new();
    if choice.cards.iter().any(|card| !cards.insert(card.value)) {
        return Err(WireError::new(
            super::WireErrorKind::DuplicateKey,
            "discard_placement.cards",
        ));
    }
    Ok(VisibleDiscardPlacementDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        cards: choice.cards.into_iter().map(|card| card.value).collect(),
    })
}

pub(super) fn decode_component_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleComponentDecision, WireError> {
    let wire::typed_decision::Request::Component(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    if choice.candidates.is_empty() {
        return Err(WireError::new(
            super::WireErrorKind::EmptyCollection,
            "component.candidates",
        ));
    }
    let mut seen = BTreeSet::new();
    let mut recipient_domain = None;
    let candidates = choice
        .candidates
        .into_iter()
        .map(|candidate| {
            let component = match (candidate.component, candidate.choice_id) {
                (Some(component), 0) => VisibleComponentId::Host(decode_component_id(
                    Some(component),
                    "component.candidate.component",
                )?),
                (None, id) if id != 0 => VisibleComponentId::Recipient(id),
                _ => {
                    return Err(WireError::new(
                        super::WireErrorKind::InvalidId,
                        "component.candidate.identity",
                    ));
                }
            };
            let is_recipient = matches!(component, VisibleComponentId::Recipient(_));
            if recipient_domain
                .replace(is_recipient)
                .is_some_and(|old| old != is_recipient)
            {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDomain,
                    "component.candidates",
                ));
            }
            if !seen.insert(component) {
                return Err(WireError::new(
                    super::WireErrorKind::DuplicateKey,
                    "component.candidates",
                ));
            }
            Ok(VisibleComponentCandidate {
                component,
                definition: decode_card_id(candidate.definition, "component.candidate.definition")?,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    Ok(VisibleComponentDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        candidates,
    })
}
