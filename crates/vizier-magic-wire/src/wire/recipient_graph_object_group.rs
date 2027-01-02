//! Recipient-bound multi-object continuation while a spell or ability resolves.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, CardPack, SemanticCompletedSacrificeSlot, SemanticObjectReference,
    SemanticPendingObjectGroup, SemanticPendingSubject, SemanticPriorObjectGroup,
    SemanticSnapshotHandle,
};

use super::{
    Wired, decode_object_group_choice_kind, decode_reference, encode_object_group_choice_kind,
    encode_pending_subject, encode_reference, ids, invalid, nonzero, proto,
    semantic_pending_subject,
};

pub(super) fn encode_pending_object_group(
    value: &SemanticPendingObjectGroup,
) -> Wired<proto::PendingObjectGroup> {
    if value
        .mode_position
        .is_some_and(|position| position == 0 || position > 64)
    {
        return Err(invalid("graph.pending_object_group.mode_position"));
    }
    validate_resource_phase(value)?;
    validate_mandatory_payment(value)?;
    validate_optional_sacrifice_or_damage(value)?;
    validate_commander_return(value)?;
    validate_completed_sacrifice(value)?;
    let (subject, subject_kind, ordinal) = encode_pending_subject(value.subject);
    if ordinal.is_some() || !matches!(subject_kind, 1 | 2 | 3 | 5 | 7 | 8 | 10) {
        return Err(invalid("graph.pending_object_group.subject"));
    }
    check_combat_subject(value.subject, value.combat_declaration.is_some())?;
    if !value.prior_placements.is_empty()
        && !matches!(value.subject, SemanticPendingSubject::ResolutionSpell(_))
    {
        return Err(invalid("graph.pending_object_group.prior_placements"));
    }
    check_draw_subject(
        value.subject,
        value.kind,
        value.source.is_some(),
        value.prior.len(),
        value.inspected.len(),
    )?;
    Ok(proto::PendingObjectGroup {
        completed_sacrifice_slots: value
            .completed_sacrifice_slots
            .iter()
            .map(|slot| {
                Ok(proto::CompletedSacrificeSlot {
                    player: slot.player.0,
                    role: u32::from(slot.role),
                    newly_eligible: slot.newly_eligible.iter().map(|handle| handle.0).collect(),
                    selected: slot
                        .selected
                        .map(|reference| {
                            ids::reference(&reference).map(|reference| encode_reference(&reference))
                        })
                        .transpose()?,
                })
            })
            .collect::<Wired<_>>()?,
        optional_sacrifice_or_damage: value.optional_sacrifice_or_damage,
        mandatory_payment: value.mandatory_payment,
        mode_position: value.mode_position,
        resource_payment: value.resource_payment.map(u32::from),
        subject,
        subject_kind,
        combat_declaration: super::combat_declaration::encode(value.combat_declaration.as_ref())?,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        source: value.source.map(|handle| handle.0),
        kind: encode_object_group_choice_kind(value.kind),
        minimum: value.minimum,
        maximum: value.maximum,
        ordered: value.ordered,
        candidates: value.candidates.iter().map(|handle| handle.0).collect(),
        prior: value.prior.iter().map(encode_prior).collect(),
        prior_placements: super::discard_placement::encode_prior(&value.prior_placements)?,
        inspected: value
            .inspected
            .iter()
            .map(super::object_choice::encode_inspected)
            .collect::<Wired<_>>()?,
    })
}

pub(super) fn semantic_pending_object_group(
    value: proto::PendingObjectGroup,
    pack: &CardPack,
) -> Wired<SemanticPendingObjectGroup> {
    if value
        .mode_position
        .is_some_and(|position| position == 0 || position > 64)
    {
        return Err(invalid("graph.pending_object_group.mode_position"));
    }
    let subject = if value.subject_kind == 8 && value.subject == 0 {
        SemanticPendingSubject::CombatDeclaration
    } else {
        semantic_pending_subject(
            value.subject,
            value.subject_kind,
            None,
            "graph.pending_object_group.subject",
        )?
    };
    let combat_declaration = super::combat_declaration::decode(value.combat_declaration)?;
    check_combat_subject(subject, combat_declaration.is_some())?;
    if !matches!(
        subject,
        SemanticPendingSubject::Cast(_)
            | SemanticPendingSubject::CastBack(_)
            | SemanticPendingSubject::ResolutionSpell(_)
            | SemanticPendingSubject::ResolutionAbility(_)
            | SemanticPendingSubject::CombatDeclaration
            | SemanticPendingSubject::TurnBoundary
            | SemanticPendingSubject::SpecialAction(_)
    ) {
        return Err(invalid("graph.pending_object_group.subject"));
    }
    let kind = decode_object_group_choice_kind(value.kind, "graph.pending_object_group.kind")?;
    let prior_placements = super::discard_placement::decode_prior(value.prior_placements)?;
    if !prior_placements.is_empty()
        && !matches!(subject, SemanticPendingSubject::ResolutionSpell(_))
    {
        return Err(invalid("graph.pending_object_group.prior_placements"));
    }
    check_draw_subject(
        subject,
        kind,
        value.source.is_some(),
        value.prior.len(),
        value.inspected.len(),
    )?;
    let decoded = SemanticPendingObjectGroup {
        completed_sacrifice_slots: value
            .completed_sacrifice_slots
            .into_iter()
            .map(|slot| {
                Ok(SemanticCompletedSacrificeSlot {
                    player: PlayerId(slot.player),
                    role: u8::try_from(slot.role).map_err(|_| invalid("graph.sacrifice.role"))?,
                    newly_eligible: slot
                        .newly_eligible
                        .into_iter()
                        .map(SemanticSnapshotHandle)
                        .collect(),
                    selected: slot
                        .selected
                        .map(|reference| ids::semantic_reference(&decode_reference(reference)?))
                        .transpose()?,
                })
            })
            .collect::<Wired<_>>()?,
        optional_sacrifice_or_damage: value.optional_sacrifice_or_damage,
        mandatory_payment: value.mandatory_payment,
        mode_position: value.mode_position,
        resource_payment: value
            .resource_payment
            .map(|value| {
                u16::try_from(value)
                    .map_err(|_| invalid("graph.pending_object_group.resource_payment"))
            })
            .transpose()?,
        subject,
        combat_declaration,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        source: value
            .source
            .map(|handle| nonzero(handle, "graph.pending_object_group.source").map(AnalysisHandle))
            .transpose()?,
        kind,
        minimum: value.minimum,
        maximum: value.maximum,
        ordered: value.ordered,
        candidates: value
            .candidates
            .into_iter()
            .map(|handle| {
                nonzero(handle, "graph.pending_object_group.candidates").map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
        inspected: value
            .inspected
            .into_iter()
            .map(|card| {
                super::object_choice::decode_inspected(
                    card,
                    pack,
                    "graph.pending_object_group.inspected",
                )
            })
            .collect::<Wired<_>>()?,
        prior: value
            .prior
            .into_iter()
            .map(|prior| decode_prior(prior, "graph.pending_object_group.prior"))
            .collect::<Wired<_>>()?,
        prior_placements,
    };
    validate_resource_phase(&decoded)?;
    validate_mandatory_payment(&decoded)?;
    validate_optional_sacrifice_or_damage(&decoded)?;
    validate_commander_return(&decoded)?;
    validate_completed_sacrifice(&decoded)?;
    Ok(decoded)
}

fn validate_commander_return(value: &SemanticPendingObjectGroup) -> Wired<()> {
    let host = value.kind == vizier_magic::ObjectGroupChoiceKind::FaceUpHost;
    // 903.9a asks at a turn boundary, 903.9b as an object resolves.
    let boundary = value.subject == SemanticPendingSubject::TurnBoundary;
    let resolving = !host
        && matches!(
            value.subject,
            SemanticPendingSubject::ResolutionSpell(_)
                | SemanticPendingSubject::ResolutionAbility(_)
        );
    if (host || value.kind == vizier_magic::ObjectGroupChoiceKind::CommanderReturn)
        && (!(boundary || resolving)
            || value.source.is_some()
            || value.minimum != 0
            || value.maximum as usize != if host { 1 } else { value.candidates.len() }
            || value.candidates.is_empty()
            || value.ordered
            || (boundary && !value.prior.is_empty())
            || !value.prior_placements.is_empty()
            || !value.inspected.is_empty()
            || value.optional_sacrifice_or_damage
            || value.mandatory_payment
            || value.resource_payment.is_some()
            || (!resolving && value.mode_position.is_some())
            || value.combat_declaration.is_some()
            || value
                .candidates
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != value.candidates.len())
    {
        return Err(invalid("graph.pending_object_group.commander_return"));
    }
    Ok(())
}

fn validate_optional_sacrifice_or_damage(value: &SemanticPendingObjectGroup) -> Wired<()> {
    if value.optional_sacrifice_or_damage
        && (value.kind != vizier_magic::ObjectGroupChoiceKind::SacrificePermanents
            || !matches!(value.subject, SemanticPendingSubject::ResolutionAbility(_))
            || value.minimum != 0
            || value.ordered
            || value.source.is_some()
            || value.resource_payment.is_some()
            || value.mode_position.is_some()
            || !value.prior.is_empty()
            || !value.prior_placements.is_empty()
            || !value.inspected.is_empty())
    {
        return Err(invalid(
            "graph.pending_object_group.optional_sacrifice_or_damage",
        ));
    }
    Ok(())
}

fn check_combat_subject(subject: SemanticPendingSubject, declared: bool) -> Wired<()> {
    if (subject == SemanticPendingSubject::CombatDeclaration) != declared {
        return Err(invalid("graph.pending_object_group.combat_declaration"));
    }
    Ok(())
}

pub(super) fn encode_prior(prior: &SemanticPriorObjectGroup) -> proto::PriorObjectGroup {
    proto::PriorObjectGroup {
        decision_player: prior.decision_player.0,
        source: prior.source.map(|handle| handle.0),
        kind: encode_object_group_choice_kind(prior.kind),
        minimum: prior.minimum,
        maximum: prior.maximum,
        ordered: prior.ordered,
        candidates: prior.candidates.iter().map(|handle| handle.0).collect(),
        selected: prior.selected.iter().map(|handle| handle.0).collect(),
    }
}

pub(super) fn decode_prior(
    prior: proto::PriorObjectGroup,
    field: &'static str,
) -> Wired<SemanticPriorObjectGroup> {
    if prior.decision_player == 0 {
        return Err(invalid(field));
    }
    Ok(SemanticPriorObjectGroup {
        decision_player: PlayerId(prior.decision_player),
        source: prior
            .source
            .map(|handle| nonzero(handle, field).map(AnalysisHandle))
            .transpose()?,
        kind: decode_object_group_choice_kind(prior.kind, field)?,
        minimum: prior.minimum,
        maximum: prior.maximum,
        ordered: prior.ordered,
        candidates: prior
            .candidates
            .into_iter()
            .map(|handle| nonzero(handle, field).map(AnalysisHandle))
            .collect::<Wired<_>>()?,
        selected: prior
            .selected
            .into_iter()
            .map(|handle| nonzero(handle, field).map(AnalysisHandle))
            .collect::<Wired<_>>()?,
    })
}

fn check_draw_subject(
    subject: SemanticPendingSubject,
    kind: vizier_magic::ObjectGroupChoiceKind,
    source: bool,
    prior: usize,
    inspected: usize,
) -> Wired<()> {
    if matches!(subject, SemanticPendingSubject::SpecialAction(_))
        && (kind != vizier_magic::ObjectGroupChoiceKind::LibrarySelection
            || source
            || prior != 0
            || inspected != 0)
    {
        return Err(invalid("graph.pending_object_group.subject"));
    }
    if matches!(
        subject,
        SemanticPendingSubject::Cast(_) | SemanticPendingSubject::CastBack(_)
    ) && (kind != vizier_magic::ObjectGroupChoiceKind::CostPayment
        || !source
        || prior != 0
        || inspected != 0)
    {
        return Err(invalid("graph.pending_object_group.evidence"));
    }
    Ok(())
}

fn validate_mandatory_payment(value: &SemanticPendingObjectGroup) -> Wired<()> {
    if value.mandatory_payment
        && (value.kind != vizier_magic::ObjectGroupChoiceKind::CostPayment
            || !matches!(value.subject, SemanticPendingSubject::ResolutionAbility(_)))
    {
        return Err(invalid("graph.pending_object_group.mandatory_payment"));
    }
    Ok(())
}

fn validate_resource_phase(value: &SemanticPendingObjectGroup) -> Wired<()> {
    let Some(ordinal) = value.resource_payment else {
        return Ok(());
    };
    if ordinal >= vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || !matches!(
            value.subject,
            SemanticPendingSubject::ResolutionSpell(_)
                | SemanticPendingSubject::ResolutionAbility(_)
        )
        || value.kind != vizier_magic::ObjectGroupChoiceKind::SacrificePermanents
        || value.source.is_none()
        || value.combat_declaration.is_some()
        || value.prior.len() > 2
        || value.prior.iter().any(|prior| {
            prior.kind != value.kind
                || prior.source != value.source
                || prior.decision_player != value.decision_player
                || prior.minimum != 1
                || prior.maximum != 1
                || prior.ordered
                || prior.selected.len() != 1
        })
        || !value.prior_placements.is_empty()
        || !value.inspected.is_empty()
    {
        return Err(invalid("graph.pending_object_group.resource_payment"));
    }
    Ok(())
}

fn validate_completed_sacrifice(value: &SemanticPendingObjectGroup) -> Wired<()> {
    let slots = &value.completed_sacrifice_slots;
    if slots.is_empty() {
        return Ok(());
    }
    if let SemanticPendingSubject::ResolutionAbility(source) = value.subject
        && value.kind == vizier_magic::ObjectGroupChoiceKind::LibrarySelection
        && value.source == Some(source)
        && value.minimum == 0
        && value.maximum == 1
        && !value.ordered
        && !value.mandatory_payment
        && !value.optional_sacrifice_or_damage
        && value.mode_position.is_none()
        && value.resource_payment.is_none()
        && value.combat_declaration.is_none()
        && value.inspected.is_empty()
        && value.prior.is_empty()
        && value.prior_placements.is_empty()
        && slots.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        && slots.iter().all(|slot| {
            slot.player.0 != 0
                && slot.role == 0
                && slot.newly_eligible.is_empty()
                && matches!(
                    slot.selected,
                    Some(SemanticObjectReference::Snapshot(_)) | None
                )
        })
        && slots
            .iter()
            .map(|slot| slot.player)
            .collect::<BTreeSet<_>>()
            .len()
            == slots.len()
    {
        // Full live-link and snapshot authentication happens against the
        // pinned program when independently reconstructing this resolution.
        return Ok(());
    }
    if value.kind != vizier_magic::ObjectGroupChoiceKind::SacrificePermanents
        || !matches!(value.subject, SemanticPendingSubject::ResolutionSpell(_))
        || value.mandatory_payment
        || value.optional_sacrifice_or_damage
        || value.resource_payment.is_some()
        || value.mode_position.is_some()
        || value.source.is_some()
        || !value.inspected.is_empty()
        || !value.prior.is_empty()
        || !value.prior_placements.is_empty()
        || slots.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) * 2
        || slots
            .iter()
            .map(|slot| slot.newly_eligible.len())
            .fold(0usize, usize::saturating_add)
            > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) * 2
        || slots.iter().enumerate().any(|(index, slot)| {
            slot.player.0 == 0
                || !slot.newly_eligible.is_empty() && slot.selected.is_some()
                || slot.newly_eligible.iter().any(|handle| handle.0 == 0)
                || slot
                    .newly_eligible
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                    .len()
                    != slot.newly_eligible.len()
                || usize::from(slot.role) != index % 2
                || (slot.role == 1 && slots[index - 1].player != slot.player)
        })
        || !slots.iter().any(|slot| {
            matches!(slot.selected, Some(SemanticObjectReference::Snapshot(_)))
                || !slot.newly_eligible.is_empty()
        })
    {
        return Err(invalid("graph.pending_object_group.completed_sacrifices"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_magic::ObjectGroupChoiceKind;

    #[test]
    fn completed_sacrifice_slots_require_historical_eligibility_and_exact_roles() {
        let group = SemanticPendingObjectGroup {
            mandatory_payment: false,
            optional_sacrifice_or_damage: false,
            mode_position: None,
            resource_payment: None,
            subject: SemanticPendingSubject::ResolutionSpell(AnalysisHandle(4)),
            combat_declaration: None,
            command_player: PlayerId(1),
            decision_player: PlayerId(3),
            source: None,
            kind: ObjectGroupChoiceKind::SacrificePermanents,
            minimum: 1,
            maximum: 1,
            ordered: false,
            candidates: vec![AnalysisHandle(5), AnalysisHandle(6)],
            inspected: Vec::new(),
            prior: Vec::new(),
            prior_placements: Vec::new(),
            completed_sacrifice_slots: vec![
                SemanticCompletedSacrificeSlot {
                    player: PlayerId(2),
                    role: 0,
                    newly_eligible: vec![],
                    selected: Some(SemanticObjectReference::Snapshot(SemanticSnapshotHandle(1))),
                },
                SemanticCompletedSacrificeSlot {
                    player: PlayerId(2),
                    role: 1,
                    newly_eligible: vec![],
                    selected: Some(SemanticObjectReference::Present(AnalysisHandle(9))),
                },
            ],
        };
        let encoded = encode_pending_object_group(&group).expect("completed public APNAP prefix");
        assert_eq!(encoded.completed_sacrifice_slots[0].role, 0);
        assert_eq!(encoded.completed_sacrifice_slots[1].role, 1);
        let mut forged = group.clone();
        forged.completed_sacrifice_slots[1].player = PlayerId(3);
        assert!(encode_pending_object_group(&forged).is_err());
        let mut forged = group.clone();
        forged.completed_sacrifice_slots[0].role = 1;
        assert!(encode_pending_object_group(&forged).is_err());
        let mut forged = group.clone();
        forged.completed_sacrifice_slots[0].selected =
            Some(SemanticObjectReference::Present(AnalysisHandle(8)));
        assert!(encode_pending_object_group(&forged).is_err());
        let mut forged = group.clone();
        forged.kind = ObjectGroupChoiceKind::LibrarySelection;
        assert!(encode_pending_object_group(&forged).is_err());

        let mut forged = group;
        forged.completed_sacrifice_slots[0].selected = None;
        forged.completed_sacrifice_slots[0].newly_eligible = vec![SemanticSnapshotHandle(2)];
        encode_pending_object_group(&forged).expect("evidence of a role that had no legal choice");
        forged.completed_sacrifice_slots[0].selected =
            Some(SemanticObjectReference::Present(AnalysisHandle(8)));
        assert!(encode_pending_object_group(&forged).is_err());
    }
}
