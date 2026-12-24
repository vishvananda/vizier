//! The chooser-scoped resolution object-choice part of the recipient graph.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, CardPack, SemanticInspectedCard, SemanticObjectChoiceOrigin,
    SemanticPendingObjectChoice, SemanticPendingSubject, SemanticSnapshotHandle,
};

use super::{
    WireError, WireErrorKind, Wired, encode_pending_subject, invalid, nonzero, proto,
    semantic_pending_subject,
};

#[path = "recipient_graph_static_object_choice.rs"]
mod static_choice;

pub(super) fn encode_pending_object_choice(
    value: &SemanticPendingObjectChoice,
) -> Wired<proto::PendingObjectChoice> {
    validate_random_hand_shape(value)?;
    validate_effect_shape(value)?;
    validate_connive_shape(value)?;
    validate_retained_shape(value)?;
    validate_explicit_look(value)?;
    static_choice::validate(value)?;
    let (subject, subject_kind, ability_ordinal) = encode_pending_subject(value.subject);
    Ok(proto::PendingObjectChoice {
        subject,
        subject_kind,
        ability_ordinal,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        candidates: value.candidates.iter().map(|handle| handle.0).collect(),
        chosen: value.chosen.iter().map(|handle| handle.0).collect(),
        retained_candidates: value
            .retained_candidates
            .iter()
            .map(|(candidate, snapshot)| proto::RetainedSourceCandidate {
                candidate: candidate.0,
                snapshot: snapshot.0,
            })
            .collect(),
        inspected: value
            .inspected
            .iter()
            .map(encode_inspected)
            .collect::<Wired<_>>()?,
        origin: match value.origin {
            SemanticObjectChoiceOrigin::EvaluatedBlight => 6,
            SemanticObjectChoiceOrigin::Direct => 0,
            SemanticObjectChoiceOrigin::EvaluatedDrawCast => 7,
            SemanticObjectChoiceOrigin::EvaluatedSource => 1,
            SemanticObjectChoiceOrigin::EvaluatedDiscard => 2,
            SemanticObjectChoiceOrigin::EvaluatedRandomHandLife => 3,
            SemanticObjectChoiceOrigin::EvaluatedConnive { .. } => 4,
            SemanticObjectChoiceOrigin::EvaluatedPopulate { .. } => 5,
            SemanticObjectChoiceOrigin::EvaluatedCloakSubset { .. } => 8,
            SemanticObjectChoiceOrigin::EvaluatedEntryCopy => 9,
        },
        cloak_mode_position: match value.origin {
            SemanticObjectChoiceOrigin::EvaluatedCloakSubset { mode_position } => mode_position,
            SemanticObjectChoiceOrigin::EvaluatedPopulate { .. }
            | SemanticObjectChoiceOrigin::EvaluatedBlight
            | SemanticObjectChoiceOrigin::EvaluatedEntryCopy
            | SemanticObjectChoiceOrigin::Direct
            | SemanticObjectChoiceOrigin::EvaluatedDrawCast
            | SemanticObjectChoiceOrigin::EvaluatedSource
            | SemanticObjectChoiceOrigin::EvaluatedDiscard
            | SemanticObjectChoiceOrigin::EvaluatedRandomHandLife
            | SemanticObjectChoiceOrigin::EvaluatedConnive { .. } => None,
        },
        populate_remaining: match value.origin {
            SemanticObjectChoiceOrigin::EvaluatedPopulate { remaining } => remaining,
            SemanticObjectChoiceOrigin::EvaluatedCloakSubset { .. }
            | SemanticObjectChoiceOrigin::EvaluatedBlight
            | SemanticObjectChoiceOrigin::EvaluatedEntryCopy
            | SemanticObjectChoiceOrigin::Direct
            | SemanticObjectChoiceOrigin::EvaluatedDrawCast
            | SemanticObjectChoiceOrigin::EvaluatedSource
            | SemanticObjectChoiceOrigin::EvaluatedDiscard
            | SemanticObjectChoiceOrigin::EvaluatedRandomHandLife
            | SemanticObjectChoiceOrigin::EvaluatedConnive { .. } => 0,
        },
        connive_occurrence: match value.origin {
            SemanticObjectChoiceOrigin::EvaluatedConnive { occurrence } => occurrence,
            SemanticObjectChoiceOrigin::EvaluatedCloakSubset { .. }
            | SemanticObjectChoiceOrigin::EvaluatedBlight
            | SemanticObjectChoiceOrigin::EvaluatedPopulate { .. }
            | SemanticObjectChoiceOrigin::EvaluatedEntryCopy
            | SemanticObjectChoiceOrigin::Direct
            | SemanticObjectChoiceOrigin::EvaluatedDrawCast
            | SemanticObjectChoiceOrigin::EvaluatedSource
            | SemanticObjectChoiceOrigin::EvaluatedDiscard
            | SemanticObjectChoiceOrigin::EvaluatedRandomHandLife => 0,
        },
        explicit_look: value.explicit_look,
        ordered_inspection: value
            .ordered_inspection
            .iter()
            .map(|handle| handle.0)
            .collect(),
    })
}

pub(super) fn semantic_pending_object_choice(
    value: proto::PendingObjectChoice,
    pack: &CardPack,
) -> Wired<SemanticPendingObjectChoice> {
    let subject = semantic_pending_subject(
        value.subject,
        value.subject_kind,
        value.ability_ordinal,
        "graph.pending_object_choice.subject",
    )?;
    if value.origin <= 9
        && ((value.origin != 5 && value.populate_remaining != 0)
            || (value.origin != 4 && value.connive_occurrence != 0)
            || (value.origin != 8 && value.cloak_mode_position.is_some()))
    {
        return Err(invalid("graph.pending_object_choice.progress"));
    }
    let choice = SemanticPendingObjectChoice {
        subject,
        origin: match value.origin {
            8 if value.populate_remaining == 0
                && value.connive_occurrence == 0
                && value
                    .cloak_mode_position
                    .is_none_or(|mode| mode > 0 && mode <= 64) =>
            {
                SemanticObjectChoiceOrigin::EvaluatedCloakSubset {
                    mode_position: value.cloak_mode_position,
                }
            }
            5 if value.populate_remaining > 0 => SemanticObjectChoiceOrigin::EvaluatedPopulate {
                remaining: value.populate_remaining,
            },
            6 => SemanticObjectChoiceOrigin::EvaluatedBlight,
            9 => SemanticObjectChoiceOrigin::EvaluatedEntryCopy,
            0 => SemanticObjectChoiceOrigin::Direct,
            7 if value.populate_remaining == 0 && value.connive_occurrence == 0 => {
                SemanticObjectChoiceOrigin::EvaluatedDrawCast
            }
            1 => SemanticObjectChoiceOrigin::EvaluatedSource,
            2 => SemanticObjectChoiceOrigin::EvaluatedDiscard,
            3 => SemanticObjectChoiceOrigin::EvaluatedRandomHandLife,
            4 if value.connive_occurrence < u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) => {
                SemanticObjectChoiceOrigin::EvaluatedConnive {
                    occurrence: value.connive_occurrence,
                }
            }
            _ => {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "graph.pending_object_choice.origin",
                ));
            }
        },
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        candidates: value
            .candidates
            .into_iter()
            .map(|handle| {
                nonzero(handle, "graph.pending_object_choice.candidates").map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
        chosen: value
            .chosen
            .into_iter()
            .map(|handle| nonzero(handle, "graph.pending_object_choice.chosen").map(AnalysisHandle))
            .collect::<Wired<_>>()?,
        retained_candidates: decode_retained_candidates(value.retained_candidates)?,
        inspected: value
            .inspected
            .into_iter()
            .map(|card| decode_inspected(card, pack, "graph.pending_object_choice.inspected"))
            .collect::<Wired<_>>()?,
        explicit_look: value.explicit_look,
        ordered_inspection: value
            .ordered_inspection
            .into_iter()
            .map(|handle| {
                nonzero(handle, "graph.pending_object_choice.ordered_inspection")
                    .map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
    };
    static_choice::validate(&choice)?;
    validate_explicit_look(&choice)?;
    validate_random_hand_shape(&choice)?;
    validate_effect_shape(&choice)?;
    validate_connive_shape(&choice)?;
    validate_retained_shape(&choice)?;
    if value.origin != 4 && value.connive_occurrence != 0 {
        return Err(invalid("graph.pending_object_choice.connive_occurrence"));
    }
    Ok(choice)
}

fn decode_retained_candidates(
    rows: Vec<proto::RetainedSourceCandidate>,
) -> Wired<BTreeMap<AnalysisHandle, SemanticSnapshotHandle>> {
    let mut result = BTreeMap::new();
    let mut previous = 0;
    for row in rows {
        let candidate = nonzero(
            row.candidate,
            "graph.pending_object_choice.retained.candidate",
        )?;
        let snapshot = nonzero(
            row.snapshot,
            "graph.pending_object_choice.retained.snapshot",
        )?;
        if candidate <= previous {
            return Err(invalid("graph.pending_object_choice.retained.order"));
        }
        previous = candidate;
        result.insert(AnalysisHandle(candidate), SemanticSnapshotHandle(snapshot));
    }
    Ok(result)
}

fn validate_explicit_look(choice: &SemanticPendingObjectChoice) -> Wired<()> {
    if choice.explicit_look
        && (choice.origin != SemanticObjectChoiceOrigin::Direct
            || choice.ordered_inspection.is_empty())
    {
        return Err(invalid("graph.pending_object_choice.explicit_look"));
    }
    Ok(())
}

fn validate_retained_shape(choice: &SemanticPendingObjectChoice) -> Wired<()> {
    let retained = &choice.retained_candidates;
    if !retained.is_empty()
        && (choice.origin != SemanticObjectChoiceOrigin::EvaluatedSource
            || retained
                .keys()
                .any(|handle| handle.0 == 0 || !choice.candidates.contains(handle))
            || retained.values().any(|snapshot| snapshot.0 == 0)
            || retained
                .values()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != retained.len())
    {
        return Err(invalid("graph.pending_object_choice.retained"));
    }
    Ok(())
}

fn validate_connive_shape(choice: &SemanticPendingObjectChoice) -> Wired<()> {
    match choice.origin {
        SemanticObjectChoiceOrigin::EvaluatedCloakSubset { mode_position }
            if mode_position.is_some_and(|mode| mode == 0 || mode > 64)
                || !choice.inspected.is_empty()
                || !choice.ordered_inspection.is_empty()
                || !choice.retained_candidates.is_empty() =>
        {
            Err(invalid("graph.pending_object_choice.cloak_subset"))
        }
        SemanticObjectChoiceOrigin::EvaluatedBlight
            if !choice.chosen.is_empty()
                || !choice.inspected.is_empty()
                || !choice.ordered_inspection.is_empty()
                || !choice.retained_candidates.is_empty() =>
        {
            Err(invalid("graph.pending_object_choice.blight"))
        }

        SemanticObjectChoiceOrigin::EvaluatedConnive { occurrence }
            if occurrence >= u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                || !choice.inspected.is_empty()
                || !choice.ordered_inspection.is_empty() =>
        {
            Err(invalid("graph.pending_object_choice.connive_occurrence"))
        }
        SemanticObjectChoiceOrigin::EvaluatedPopulate { remaining }
            if remaining <= 0
                || !choice.chosen.is_empty()
                || !choice.inspected.is_empty()
                || !choice.ordered_inspection.is_empty()
                || !choice.retained_candidates.is_empty() =>
        {
            Err(invalid("graph.pending_object_choice.populate"))
        }
        SemanticObjectChoiceOrigin::EvaluatedEntryCopy
            if choice.candidates.is_empty()
                || !choice.chosen.is_empty()
                || !choice.inspected.is_empty()
                || !choice.ordered_inspection.is_empty()
                || !choice.retained_candidates.is_empty()
                || choice.explicit_look
                || !matches!(
                    choice.subject,
                    SemanticPendingSubject::ResolutionSpell(_)
                        | SemanticPendingSubject::ResolutionAbility(_)
                        | SemanticPendingSubject::ReturnEntry(_)
                ) =>
        {
            Err(invalid("graph.pending_object_choice.entry_copy"))
        }
        SemanticObjectChoiceOrigin::EvaluatedEntryCopy
        | SemanticObjectChoiceOrigin::EvaluatedBlight
        | SemanticObjectChoiceOrigin::EvaluatedPopulate { .. }
        | SemanticObjectChoiceOrigin::EvaluatedCloakSubset { .. }
        | SemanticObjectChoiceOrigin::EvaluatedConnive { .. }
        | SemanticObjectChoiceOrigin::Direct
        | SemanticObjectChoiceOrigin::EvaluatedDrawCast
        | SemanticObjectChoiceOrigin::EvaluatedSource
        | SemanticObjectChoiceOrigin::EvaluatedDiscard
        | SemanticObjectChoiceOrigin::EvaluatedRandomHandLife => Ok(()),
    }
}

fn validate_effect_shape(choice: &SemanticPendingObjectChoice) -> Wired<()> {
    if matches!(choice.subject, SemanticPendingSubject::SpecialAction(_))
        && (choice.origin != SemanticObjectChoiceOrigin::Direct
            || !choice.inspected.is_empty()
            || !choice.ordered_inspection.is_empty())
    {
        return Err(invalid("graph.pending_object_choice.effect"));
    }
    Ok(())
}

fn validate_random_hand_shape(choice: &SemanticPendingObjectChoice) -> Wired<()> {
    if choice.origin != SemanticObjectChoiceOrigin::EvaluatedRandomHandLife {
        return Ok(());
    }
    let (SemanticPendingSubject::ResolutionSpell(subject)
    | SemanticPendingSubject::ResolutionAbility(subject)) = choice.subject
    else {
        return Err(invalid("graph.pending_object_choice.subject"));
    };
    if choice.candidates != [subject]
        || choice.chosen.len() != 1
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
    {
        return Err(invalid("graph.pending_object_choice.random_hand_life"));
    }
    Ok(())
}

pub(super) fn encode_inspected(card: &SemanticInspectedCard) -> Wired<proto::InspectedLibraryCard> {
    Ok(proto::InspectedLibraryCard {
        handle: card.handle.0,
        definition: card.definition.index(),
        owner: card.owner.0,
        depth: card.depth,
        perpetual: super::encode_record(&card.perpetual)?,
    })
}

pub(super) fn decode_inspected(
    card: proto::InspectedLibraryCard,
    pack: &CardPack,
    field: &'static str,
) -> Wired<SemanticInspectedCard> {
    let definition = CardDefId::from_index(card.definition);
    if pack.catalog().card(definition).is_none() {
        return Err(WireError::new(
            WireErrorKind::InvalidContentReference,
            field,
        ));
    }
    Ok(SemanticInspectedCard {
        handle: AnalysisHandle(nonzero(card.handle, field)?),
        definition,
        owner: PlayerId(card.owner),
        depth: card.depth,
        perpetual: super::decode_record(card.perpetual, field)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_inspection_round_trips() {
        let pack = CardPack::from_json_lines(
            r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#,
        )
        .expect("pack");
        let definition = pack.id_for_name("Forest").expect("Forest");
        let choice = SemanticPendingObjectChoice {
            subject: SemanticPendingSubject::ResolutionSpell(AnalysisHandle(10)),
            origin: SemanticObjectChoiceOrigin::Direct,
            command_player: PlayerId(1),
            decision_player: PlayerId(1),
            candidates: vec![AnalysisHandle(21), AnalysisHandle(22)],
            chosen: Vec::new(),
            retained_candidates: BTreeMap::new(),
            inspected: vec![
                SemanticInspectedCard {
                    handle: AnalysisHandle(21),
                    definition,
                    owner: PlayerId(1),
                    depth: None,
                    perpetual: Vec::new(),
                },
                SemanticInspectedCard {
                    handle: AnalysisHandle(22),
                    definition,
                    owner: PlayerId(1),
                    depth: None,
                    perpetual: Vec::new(),
                },
            ],
            ordered_inspection: vec![AnalysisHandle(22), AnalysisHandle(21)],
            explicit_look: true,
        };
        let encoded = encode_pending_object_choice(&choice).expect("encode");
        assert_eq!(
            semantic_pending_object_choice(encoded.clone(), &pack).expect("decode"),
            choice
        );
        let mut invalid = encoded;
        invalid.ordered_inspection[0] = 0;
        assert!(semantic_pending_object_choice(invalid, &pack).is_err());

        let mut populate = choice.clone();
        populate.origin = SemanticObjectChoiceOrigin::EvaluatedPopulate { remaining: 2 };
        populate.inspected.clear();
        populate.ordered_inspection.clear();
        populate.explicit_look = false;
        let encoded = encode_pending_object_choice(&populate).expect("populate");
        assert_eq!(
            semantic_pending_object_choice(encoded.clone(), &pack).unwrap(),
            populate
        );
        for mutation in 0..6 {
            let mut malformed = encoded.clone();
            match mutation {
                0 => malformed.populate_remaining = 0,
                1 => malformed.populate_remaining = -1,
                2 => malformed.origin = 99,
                3 => malformed.origin = 0,
                4 => malformed.chosen.push(21),
                _ => malformed.connive_occurrence = 1,
            }
            assert!(semantic_pending_object_choice(malformed, &pack).is_err());
        }

        let mut source = choice;
        source.origin = SemanticObjectChoiceOrigin::EvaluatedSource;
        source.inspected.clear();
        source.ordered_inspection.clear();
        source.explicit_look = false;
        source
            .retained_candidates
            .insert(AnalysisHandle(21), SemanticSnapshotHandle(1));
        let encoded = encode_pending_object_choice(&source).expect("retained source");
        assert_eq!(
            semantic_pending_object_choice(encoded.clone(), &pack).unwrap(),
            source
        );
        for mutation in 0..4 {
            let mut invalid = encoded.clone();
            match mutation {
                0 => invalid
                    .retained_candidates
                    .push(invalid.retained_candidates[0]),
                1 => invalid.retained_candidates[0].snapshot = 0,
                2 => invalid.retained_candidates[0].candidate = 99,
                _ => invalid.origin = 0,
            }
            assert!(semantic_pending_object_choice(invalid, &pack).is_err());
        }
    }
}

pub(super) mod dungeon {
    // Public marker state and authority-owned venture continuation codec.
    #![forbid(clippy::wildcard_enum_match_arm)]
    use crate::wire::recipient_graph::{
        Wired, encode_pending_subject, invalid, proto, semantic_pending_subject,
    };
    use crate::wire::{client_venture, decode_card_id, encode_card_id};
    use crate::{CardPack, SemanticDungeonProgress, SemanticDungeonVisit, SemanticPendingVenture};
    use vizier_core::PlayerId;
    pub(in crate::wire::recipient_graph) fn encode_progress(
        value: &SemanticDungeonProgress,
    ) -> proto::DungeonProgress {
        proto::DungeonProgress {
            visit: value.visit.map(|visit| proto::DungeonVisit {
                source: visit.source.0,
                definition: Some(encode_card_id(visit.definition)),
                room: u32::from(visit.room.0),
            }),
            completed: value
                .completed
                .iter()
                .copied()
                .map(encode_card_id)
                .collect(),
        }
    }
    pub(in crate::wire::recipient_graph) fn decode_progress(
        value: proto::DungeonProgress,
        pack: &CardPack,
    ) -> Wired<SemanticDungeonProgress> {
        crate::wire::bounded(value.completed.len(), "graph.dungeon.completed")?;
        let visit = value
            .visit
            .map(|visit| {
                if visit.source == 0 {
                    return Err(invalid("graph.dungeon.source"));
                }
                let definition = decode_card_id(visit.definition, "graph.dungeon.definition")?;
                let room = client_venture::decode_room(visit.room)?;
                if pack
                    .catalog()
                    .dungeons
                    .get(&definition)
                    .is_none_or(|dungeon| dungeon.room(room).is_none())
                {
                    return Err(invalid("graph.dungeon.room"));
                }
                Ok(SemanticDungeonVisit {
                    source: crate::AnalysisHandle(visit.source),
                    definition,
                    room,
                })
            })
            .transpose()?;
        let completed = value
            .completed
            .into_iter()
            .map(|card| {
                let card = decode_card_id(Some(card), "graph.dungeon.completed")?;
                if !pack.catalog().dungeons.contains_key(&card) {
                    return Err(invalid("graph.dungeon.completed"));
                }
                Ok(card)
            })
            .collect::<Wired<_>>()?;
        Ok(SemanticDungeonProgress { visit, completed })
    }
    pub(in crate::wire::recipient_graph) fn encode_pending(
        value: &SemanticPendingVenture,
    ) -> Wired<proto::PendingVenture> {
        let (subject, subject_kind, ordinal) = encode_pending_subject(value.subject);
        if ordinal.is_some() || !matches!(subject_kind, 2 | 3) {
            return Err(invalid("graph.venture.subject"));
        }
        Ok(proto::PendingVenture {
            subject,
            subject_kind,
            command_player: value.command_player.0,
            decision_player: value.decision_player.0,
            options: value
                .options
                .iter()
                .copied()
                .map(client_venture::encode_option)
                .collect(),
        })
    }
    pub(in crate::wire::recipient_graph) fn decode_pending(
        value: proto::PendingVenture,
    ) -> Wired<SemanticPendingVenture> {
        let subject = semantic_pending_subject(
            value.subject,
            value.subject_kind,
            None,
            "graph.venture.subject",
        )?;
        if !matches!(
            subject,
            crate::SemanticPendingSubject::ResolutionSpell(_)
                | crate::SemanticPendingSubject::ResolutionAbility(_)
        ) || value.command_player == 0
            || value.decision_player == 0
        {
            return Err(invalid("graph.venture"));
        }
        Ok(SemanticPendingVenture {
            subject,
            command_player: PlayerId(value.command_player),
            decision_player: PlayerId(value.decision_player),
            options: client_venture::decode_options(value.options)?,
        })
    }

    #[cfg(test)]
    pub(in crate::wire::recipient_graph) fn assert_resource_phase_roundtrip(
        pack: &CardPack,
        group: &vizier_magic::SemanticPendingObjectGroup,
    ) {
        use crate::wire::recipient_graph::{encode_object_group_choice_kind, object_group};
        use vizier_magic::{AnalysisHandle, SemanticPendingSubject};
        let draw = vizier_magic::SemanticDrawCastSource {
            copied: false,
            source: AnalysisHandle(90),
            player: PlayerId(1),
            command_player: PlayerId(2),
            count: 3,
            drawn: vec![AnalysisHandle(21), AnalysisHandle(22)],
            selected: Some(AnalysisHandle(21)),
        };
        let encoded = encode_draw_cast(&draw).unwrap();
        assert_eq!(decode_draw_cast(encoded.clone()).unwrap(), draw);
        // An offered set can hold more cards than the plays it gives. The
        // graph restore bounds the set of a draw.
        let mut offered = encoded.clone();
        offered.count = 1;
        assert_eq!(
            decode_draw_cast(offered).unwrap(),
            vizier_magic::SemanticDrawCastSource {
                count: 1,
                ..draw.clone()
            }
        );
        for mutation in 0..7 {
            let mut invalid = encoded.clone();
            match mutation {
                0 => invalid.source = 0,
                1 => invalid.count = 0,
                2 => invalid.count = 1025,
                // More cards than any offer can hold.
                3 => {
                    invalid.drawn =
                        (1..=u64::from(vizier_rules::MAXIMUM_OFFERED_PLAYS) + 1).collect();
                }
                4 => invalid.drawn.push(21),
                5 => invalid.selected = Some(99),
                6 => invalid.player = 0,
                _ => unreachable!(),
            }
            assert!(
                decode_draw_cast(invalid).is_err(),
                "draw cast codec mutation {mutation}"
            );
        }
        let mut resource = group.clone();
        resource.subject = SemanticPendingSubject::ResolutionAbility(AnalysisHandle(90));
        resource.source = Some(AnalysisHandle(90));
        resource.kind = vizier_magic::ObjectGroupChoiceKind::SacrificePermanents;
        for ordinal in [0, 1, 3] {
            resource.resource_payment = Some(ordinal);
            for foreign in [false, true] {
                let mut row = resource.clone();
                if foreign {
                    row.candidates.clear();
                }
                let encoded = object_group::encode_pending_object_group(&row).unwrap();
                assert_eq!(
                    object_group::semantic_pending_object_group(encoded.clone(), pack).unwrap(),
                    row
                );
                for mutation in 0..4 {
                    let mut invalid = encoded.clone();
                    match mutation {
                        0 => invalid.resource_payment = Some(u32::MAX),
                        1 => invalid.source = None,
                        2 => invalid.subject_kind = 7,
                        3 => {
                            invalid.kind = encode_object_group_choice_kind(
                                vizier_magic::ObjectGroupChoiceKind::LibrarySelection,
                            );
                        }
                        _ => unreachable!(),
                    }
                    assert!(object_group::semantic_pending_object_group(invalid, pack).is_err());
                }
            }
        }
    }

    pub(in crate::wire::recipient_graph) fn encode_draw_cast(
        value: &vizier_magic::SemanticDrawCastSource,
    ) -> crate::wire::recipient_graph::Wired<crate::wire::recipient_graph::proto::DrawCastSource>
    {
        let encoded = crate::wire::recipient_graph::proto::DrawCastSource {
            copied: value.copied,
            source: value.source.0,
            player: value.player.0,
            command_player: value.command_player.0,
            count: u32::from(value.count),
            drawn: value.drawn.iter().map(|id| id.0).collect(),
            selected: value.selected.map(|id| id.0),
        };
        decode_draw_cast(encoded.clone())?;
        Ok(encoded)
    }
    pub(in crate::wire::recipient_graph) fn decode_draw_cast(
        value: crate::wire::recipient_graph::proto::DrawCastSource,
    ) -> crate::wire::recipient_graph::Wired<vizier_magic::SemanticDrawCastSource> {
        if value.source == 0
            || value.player == 0
            || value.command_player == 0
            || value.count == 0
            || value.count > u32::from(vizier_rules::MAXIMUM_OFFERED_PLAYS)
            // An offered set can hold more cards than the plays it gives. The
            // graph restore rebuilds the request and bounds any other set.
            || value.drawn.len() > usize::from(vizier_rules::MAXIMUM_OFFERED_PLAYS)
            || value.drawn.contains(&0)
            || value
                .drawn
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != value.drawn.len()
            || value.selected.is_some_and(|id| !value.drawn.contains(&id))
        {
            return Err(crate::wire::recipient_graph::invalid("draw_cast_source"));
        }
        Ok(vizier_magic::SemanticDrawCastSource {
            copied: value.copied,
            source: vizier_magic::AnalysisHandle(value.source),
            player: vizier_core::PlayerId(value.player),
            command_player: vizier_core::PlayerId(value.command_player),
            count: u16::try_from(value.count)
                .map_err(|_| crate::wire::recipient_graph::invalid("draw_cast_source.count"))?,
            drawn: value
                .drawn
                .into_iter()
                .map(vizier_magic::AnalysisHandle)
                .collect(),
            selected: value.selected.map(vizier_magic::AnalysisHandle),
        })
    }
}
