//! Structural checks, separate from source disclosure and stable-binding admission.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    HistoryBatch, HistoryCheckpoint, HistoryCoverage, HistoryError, HistoryFlowBaseline,
    HistoryRecord, HistoryReference, HistorySnapshotHandle, HistoryStart, HistoryUnknown,
    MAX_HISTORY_FACTS, MAX_HISTORY_FLOWS, MAX_HISTORY_PLAYERS, MAX_HISTORY_RECORDS,
    StreamHistoryFact, StreamHistoryObservation, StreamRulesHistory,
};
use crate::recipient::ObservationCursor;
use crate::state::{
    Happening, HistoryFactKind, HistoryMove, HistoryObservationError, HistoryObservationKind,
    HistoryRecipient, HistorySpan, PlayerTally, RulesHistoryFamily,
};
use std::collections::BTreeSet;
use vizier_core::PlayerId;

pub(super) fn checkpoint(value: &HistoryCheckpoint) -> Result<(), HistoryError> {
    ObservationCursor::restore(value.cursor.record()).map_err(HistoryError::Cursor)?;
    if value.projection_epoch == 0 {
        return Err(HistoryError::Epoch);
    }
    players(&value.players)?;
    if !value
        .players
        .contains(&value.cursor.record().scope.recipient)
    {
        return Err(HistoryError::Players);
    }
    if value.flows.len() > MAX_HISTORY_FLOWS
        || value
            .flows
            .iter()
            .any(|flow| flow.summary.facts.len() > MAX_HISTORY_FACTS)
        || value
            .flows
            .iter()
            .map(|flow| flow.summary.facts.len())
            .sum::<usize>()
            > MAX_HISTORY_FACTS
    {
        return Err(HistoryError::Bound);
    }
    let mut flows = BTreeSet::new();
    for flow in &value.flows {
        baseline(&flow.baseline, &value.players)?;
        if !flows.insert(flow.baseline.flow) {
            return Err(HistoryError::Flow);
        }
        for family in RulesHistoryFamily::ALL {
            let coverage = flow.coverage[family.index()];
            if !flow.baseline.capabilities.supports(family) {
                if coverage != HistoryCoverage::Unknown(HistoryUnknown::UnsupportedEvidence) {
                    return Err(HistoryError::Coverage);
                }
            } else if coverage == HistoryCoverage::Unknown(HistoryUnknown::UnsupportedEvidence) {
                return Err(HistoryError::Coverage);
            }
        }
        facts(&flow.summary.facts.to_vec(), &flow.baseline)?;
        if flow
            .summary
            .facts
            .iter()
            .any(|fact| flow.coverage[fact.kind.family().index()] != HistoryCoverage::Complete)
        {
            return Err(HistoryError::Coverage);
        }
    }
    Ok(())
}
pub(super) fn baseline(
    value: &HistoryFlowBaseline,
    participants: &[PlayerId],
) -> Result<(), HistoryError> {
    if value.flow.0 == 0 {
        return Err(HistoryError::Flow);
    }
    if value.turn.0 == 0 {
        return Err(HistoryError::Turn);
    }
    players(&value.players)?;
    if value
        .players
        .iter()
        .any(|player| !participants.contains(player))
    {
        return Err(HistoryError::Players);
    }
    if matches!(
        value.start,
        HistoryStart::Unknown(HistoryUnknown::UnsupportedEvidence)
    ) {
        return Err(HistoryError::Coverage);
    }
    Ok(())
}
fn players(value: &[PlayerId]) -> Result<(), HistoryError> {
    if value.is_empty() || value.len() > MAX_HISTORY_PLAYERS {
        return Err(HistoryError::Players);
    }
    if value.iter().any(|player| player.0 == 0)
        || value.iter().copied().collect::<BTreeSet<_>>().len() != value.len()
    {
        return Err(HistoryError::Players);
    }
    Ok(())
}
pub(super) fn batch_bound(value: &HistoryBatch) -> Result<(), HistoryError> {
    batch_units(value).map(|_| ())
}

pub(super) fn batch_units(value: &HistoryBatch) -> Result<usize, HistoryError> {
    if value.records.len() > MAX_HISTORY_RECORDS {
        return Err(HistoryError::Bound);
    }
    let mut nested = 0_usize;
    for record in &value.records {
        let count = match record {
            HistoryRecord::FlowOpened(baseline) => baseline.players.len(),
            HistoryRecord::Observed(StreamHistoryObservation {
                kind: HistoryObservationKind::CardsDrawn { cards, .. },
                ..
            }) => cards.len(),
            HistoryRecord::Observed(StreamHistoryObservation {
                kind: HistoryObservationKind::CreatureDied { arrivals, .. },
                ..
            }) => arrivals.len().checked_add(1).ok_or(HistoryError::Bound)?,
            HistoryRecord::Observed(_) => 1,
        };
        nested = nested.checked_add(count).ok_or(HistoryError::Bound)?;
        if nested > MAX_HISTORY_RECORDS {
            return Err(HistoryError::Bound);
        }
    }
    Ok(nested)
}
fn reference(value: HistoryReference) -> Result<(), HistoryError> {
    if matches!(
        value,
        HistoryReference::Present(0) | HistoryReference::Snapshot(HistorySnapshotHandle(0))
    ) {
        return Err(HistoryError::Reference);
    }
    Ok(())
}
fn present(value: HistoryReference) -> Result<(), HistoryError> {
    reference(value)?;
    if !matches!(value, HistoryReference::Present(_)) {
        return Err(HistoryError::Reference);
    }
    Ok(())
}
fn snapshot(value: HistoryReference) -> Result<(), HistoryError> {
    reference(value)?;
    if !matches!(value, HistoryReference::Snapshot(_)) {
        return Err(HistoryError::Reference);
    }
    Ok(())
}

fn death(
    snapshot_ref: HistoryReference,
    arrivals: &[HistoryReference],
) -> Result<(), HistoryError> {
    snapshot(snapshot_ref)?;
    if arrivals.len() > MAX_HISTORY_RECORDS {
        return Err(HistoryError::Bound);
    }
    let mut unique = std::collections::BTreeSet::new();
    for arrival in arrivals {
        present(*arrival)?;
        if !unique.insert(*arrival) {
            return Err(HistoryError::Reference);
        }
    }
    Ok(())
}
fn player(value: PlayerId, players: &[PlayerId]) -> Result<(), HistoryError> {
    if !players.contains(&value) {
        return Err(HistoryError::Players);
    }
    Ok(())
}
/// A departure names a snapshot, and every player of a move is at the table.
fn history_move(
    object: Option<HistoryReference>,
    change: &HistoryMove,
    players: &[PlayerId],
) -> Result<(), HistoryError> {
    if let Some(object) = object {
        if change.departed {
            snapshot(object)?;
        } else {
            reference(object)?;
        }
    }
    if !change.consistent() {
        return Err(HistoryError::Bound);
    }
    player(change.owner, players)?;
    if let Some(damaged) = change.damage.and_then(|damage| damage.player) {
        player(damaged, players)?;
    }
    if let Some(controller) = change.controller {
        player(controller, players)?;
    }
    if change.subtypes.len() > MAX_HISTORY_RECORDS
        || !change.subtypes.windows(2).all(|pair| pair[0] < pair[1])
    {
        return Err(HistoryError::Bound);
    }
    Ok(())
}
fn recipient(
    value: &HistoryRecipient<HistoryReference>,
    players: &[PlayerId],
) -> Result<(), HistoryError> {
    match value {
        HistoryRecipient::Player(value) => player(*value, players),
        HistoryRecipient::Object(value) => reference(*value),
    }
}
fn types(value: u8) -> Result<(), HistoryError> {
    let mask = vizier_content_magic::PermanentType::ALL
        .into_iter()
        .fold(0_u8, |mask, kind| mask | kind.runtime_bit());
    if value & !mask != 0 {
        return Err(HistoryError::Fact);
    }
    Ok(())
}
pub(super) fn observation(
    value: &StreamHistoryObservation,
    players: &[PlayerId],
) -> Result<(), HistoryError> {
    if value.flow.0 == 0 {
        return Err(HistoryError::Flow);
    }
    if value.turn.0 == 0 {
        return Err(HistoryError::Turn);
    }
    match &value.kind {
        HistoryObservationKind::NonlandPermanentLeft
        | HistoryObservationKind::SpellWarped
        | HistoryObservationKind::CombatEnded => {}
        HistoryObservationKind::Damage {
            source,
            source_types,
            recipient_types,
            recipient: damaged,
            amount,
        } => {
            if amount.get() <= 0 {
                return Err(HistoryError::Observation(
                    HistoryObservationError::NonpositiveDamage,
                ));
            }
            if let Some(source) = source {
                present(*source)?;
            }
            types(*source_types)?;
            types(*recipient_types)?;
            if matches!(damaged, HistoryRecipient::Player(_)) && *recipient_types != 0 {
                return Err(HistoryError::Fact);
            }
            recipient(damaged, players)?;
            if let HistoryRecipient::Object(object) = damaged {
                present(*object)?;
            }
        }
        HistoryObservationKind::LifeGained {
            player: gained,
            amount,
        } => {
            player(*gained, players)?;
            if amount.get() <= 0 {
                return Err(HistoryError::Observation(
                    HistoryObservationError::NonpositiveLifeGain,
                ));
            }
        }
        HistoryObservationKind::Paired {
            actor,
            object,
            actor_face,
            object_face,
            ..
        } => {
            if !actor_face.valid_pair_face() || !object_face.valid_pair_face() {
                return Err(HistoryError::Fact);
            }
            history_move(Some(*actor), actor_face, players)?;
            history_move(Some(*object), object_face, players)?;
        }
        HistoryObservationKind::Moved { object, change } => history_move(*object, change, players)?,
        HistoryObservationKind::Tallied {
            tally: PlayerTally::FaceDownEntry | PlayerTally::TurnedPermanentFaceUp,
            amount,
            ..
        } if amount.get() != 1 => return Err(HistoryError::Fact),
        HistoryObservationKind::Tallied {
            player: tallied,
            amount,
            ..
        } => {
            player(*tallied, players)?;
            if amount.get() <= 0 {
                return Err(HistoryError::Observation(
                    HistoryObservationError::NonpositiveTally,
                ));
            }
        }
        HistoryObservationKind::PermanentLeft { controller }
        | HistoryObservationKind::NonlandPermanentEntered { controller } => {
            player(*controller, players)?;
        }
        HistoryObservationKind::CardDiscarded {
            player: value,
            card,
        } => {
            player(*value, players)?;
            present(*card)?;
        }
        HistoryObservationKind::FriendlyTargeted { object }
        | HistoryObservationKind::Happened { object, .. } => present(*object)?,
        HistoryObservationKind::PermanentAcquired {
            permanent,
            controller,
        } => {
            player(*controller, players)?;
            present(*permanent)?;
        }
        HistoryObservationKind::CreatureDied { snapshot, arrivals } => death(*snapshot, arrivals)?,
        HistoryObservationKind::CardsDrawn {
            player: value,
            cards,
        } => {
            player(*value, players)?;
            if cards.is_empty() || cards.len() > MAX_HISTORY_RECORDS {
                return Err(HistoryError::Bound);
            }
            for card in cards.iter().flatten() {
                present(*card)?;
            }
        }
        HistoryObservationKind::AbilityCostTapped { permanent, source } => {
            if let Some(permanent) = permanent {
                present(*permanent)?;
            }
            reference(*source)?;
        }
        HistoryObservationKind::TurnBegan {
            ending,
            player: value,
        } => {
            if ending.0 == 0 {
                return Err(HistoryError::Turn);
            }
            player(*value, players)?;
        }
        HistoryObservationKind::Departed {
            old,
            snapshot: captured,
        } => {
            present(*old)?;
            snapshot(*captured)?;
        }
    }
    Ok(())
}

pub(super) fn facts(
    values: &[StreamHistoryFact],
    baseline: &HistoryFlowBaseline,
) -> Result<(), HistoryError> {
    if values.len() > MAX_HISTORY_FACTS {
        return Err(HistoryError::Bound);
    }
    let mut normalized = StreamRulesHistory::default();
    let mut draws = std::collections::BTreeMap::<PlayerId, Vec<u32>>::new();
    for fact in values {
        if fact.flow != baseline.flow
            || fact.turn.0 == 0
            || fact.turn > baseline.turn
            || fact.span != fact.kind.family().span()
            || (fact.span == HistorySpan::Turn && fact.turn != baseline.turn)
        {
            return Err(HistoryError::Fact);
        }
        fact_kind(&fact.kind, &baseline.players)?;
        if let HistoryFactKind::TurnEnded { .. } = fact.kind
            && fact.turn == baseline.turn
        {
            return Err(HistoryError::Turn);
        }
        if let HistoryFactKind::Drew {
            player, ordinal, ..
        } = fact.kind
        {
            draws.entry(player).or_default().push(ordinal);
        }
        normalized.record(fact.clone());
    }
    if normalized.facts.len() != values.len() {
        return Err(HistoryError::Fact);
    }
    for ordinals in draws.values_mut() {
        ordinals.sort_unstable();
        if ordinals
            .iter()
            .copied()
            .ne(1..=u32::try_from(ordinals.len()).map_err(|_| HistoryError::Bound)?)
        {
            return Err(HistoryError::Fact);
        }
    }
    Ok(())
}
fn fact_kind(
    value: &HistoryFactKind<HistoryReference>,
    players: &[PlayerId],
) -> Result<(), HistoryError> {
    match value {
        HistoryFactKind::NonlandPermanentLeft | HistoryFactKind::SpellWarped => {}
        HistoryFactKind::Damage {
            source,
            source_types,
            recipient_types,
            recipient: damaged,
            amount,
        } => {
            if amount.get() <= 0 {
                return Err(HistoryError::Fact);
            }
            if let Some(source) = source {
                reference(*source)?;
            }
            types(*source_types)?;
            types(*recipient_types)?;
            if matches!(damaged, HistoryRecipient::Player(_)) && *recipient_types != 0 {
                return Err(HistoryError::Fact);
            }
            recipient(damaged, players)?;
        }
        HistoryFactKind::DamagedThisGame {
            source,
            recipient: damaged,
        } => {
            reference(*source)?;
            recipient(damaged, players)?;
            if let HistoryRecipient::Object(object) = damaged {
                present(*object)?;
            }
        }
        HistoryFactKind::FriendlyTargeted { object } => present(*object)?,
        HistoryFactKind::Happened { object, happening } => match happening {
            // The observation names a live permanent. Only a later departure
            // can make the retained fact name its snapshot.
            Happening::TurnedFaceUp | Happening::NoncombatDamaged => reference(*object)?,
            Happening::Targeted
            | Happening::Tapped
            | Happening::Milled
            | Happening::RetainedDraw
            | Happening::Discarded
            | Happening::CountersPut(_)
            | Happening::AttackedPlayer(_)
            | Happening::CountersPutBy { .. }
            | Happening::ExcessDamaged(_)
            | Happening::TargetedBy(_) => present(*object)?,
        },
        HistoryFactKind::PermanentAcquired {
            permanent,
            controller,
        } => {
            player(*controller, players)?;
            reference(*permanent)?;
        }
        HistoryFactKind::Died { creature, arrivals } => death(*creature, arrivals)?,
        HistoryFactKind::Drew {
            player: value,
            card,
            ordinal,
        } => {
            player(*value, players)?;
            if *ordinal == 0 {
                return Err(HistoryError::Fact);
            }
            if let Some(card) = card {
                present(*card)?;
            }
        }
        HistoryFactKind::TappedForAbility { permanent, source } => {
            if let Some(permanent) = permanent {
                present(*permanent)?;
            }
            reference(*source)?;
        }
        HistoryFactKind::LifeGained {
            player: gained,
            amount,
        } => {
            player(*gained, players)?;
            if amount.get() <= 0 {
                return Err(HistoryError::Fact);
            }
        }
        HistoryFactKind::Paired {
            actor,
            object,
            actor_face,
            object_face,
            ..
        } => {
            if !actor_face.valid_pair_face() || !object_face.valid_pair_face() {
                return Err(HistoryError::Fact);
            }
            history_move(Some(*actor), actor_face, players)?;
            history_move(Some(*object), object_face, players)?;
        }
        HistoryFactKind::Moved { object, change } => history_move(*object, change, players)?,
        HistoryFactKind::Tallied {
            tally: PlayerTally::FaceDownEntry | PlayerTally::TurnedPermanentFaceUp,
            amount,
            ..
        } if amount.get() != 1 => return Err(HistoryError::Fact),
        HistoryFactKind::Tallied {
            player: tallied,
            amount,
            ..
        } => {
            player(*tallied, players)?;
            if amount.get() <= 0 {
                return Err(HistoryError::Fact);
            }
        }
        HistoryFactKind::PermanentLeft { controller }
        | HistoryFactKind::NonlandPermanentEntered { controller } => player(*controller, players)?,
        HistoryFactKind::Discarded {
            player: value,
            card,
        } => {
            player(*value, players)?;
            present(*card)?;
        }
        HistoryFactKind::TurnEnded { player: value } => player(*value, players)?,
    }
    Ok(())
}

#[cfg(test)]
mod cast_name_tests {
    use super::{
        HistoryError, HistoryFactKind, HistoryMove, HistoryObservationKind, HistoryReference,
        PlayerId, StreamHistoryObservation, fact_kind, observation,
    };
    use crate::recipient::history::{HistoryFlowHandle, HistoryTurnHandle};
    use std::sync::Arc;
    use vizier_content_magic::CardNameId;
    use vizier_rules::{HistoryZone, PairAct};

    fn participant() -> HistoryMove {
        HistoryMove {
            from: None,
            to: None,
            departed: false,
            card_types: 0,
            supertypes: 0,
            subtypes: smallvec::SmallVec::new(),
            colors: 0,
            mana_value: 0,
            power: 0,
            toughness: 0,
            token: false,
            attacked: false,
            kindred: false,
            sacrificed: false,
            kicked: false,
            treasure_mana: false,
            face_down: false,
            modified: false,
            keywords: smallvec::SmallVec::new(),
            cast_names: [None, None],
            controller: Some(PlayerId(1)),
            owner: PlayerId(1),
            damage: None,
        }
    }

    #[test]
    fn recipient_rejects_treasure_mana_in_departure_observations_and_facts() {
        let players = [PlayerId(1), PlayerId(2)];
        let change = Arc::new(HistoryMove {
            from: Some(HistoryZone::Graveyard),
            to: Some(HistoryZone::Stack),
            treasure_mana: true,
            face_down: true,
            departed: true,
            ..participant()
        });
        let observed = StreamHistoryObservation {
            flow: HistoryFlowHandle(1),
            turn: HistoryTurnHandle(1),
            kind: HistoryObservationKind::Moved {
                object: None,
                change: change.clone(),
            },
        };
        assert_eq!(observation(&observed, &players), Err(HistoryError::Bound));
        let fact = HistoryFactKind::Moved {
            object: None,
            change,
        };
        assert_eq!(fact_kind(&fact, &players), Err(HistoryError::Bound));
    }

    #[test]
    fn retained_names_require_the_pinned_catalog_even_after_departure() {
        let pack = crate::CardPack::from_json_lines(
            r#"{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}"#,
        )
        .unwrap();
        let catalog = pack.catalog();
        let names = catalog.registries.card_names.entries();
        assert!(!names.is_empty());
        let known = Some(CardNameId::from_index(0));
        let absent = Some(CardNameId::from_index(u32::try_from(names.len()).unwrap()));
        let moved = |cast_names| HistoryFactKind::<HistoryReference>::Moved {
            object: None,
            change: Arc::new(HistoryMove {
                to: Some(HistoryZone::Stack),
                cast_names,
                ..participant()
            }),
        };
        assert!(moved([known, None]).valid_cast_names(catalog));
        assert!(!moved([absent, None]).valid_cast_names(catalog));
        assert!(!moved([known, absent]).valid_cast_names(catalog));
    }

    #[test]
    fn paired_faces_reject_names_in_typed_observations_and_compact_facts() {
        let players = [PlayerId(1), PlayerId(2)];
        let actor = HistoryReference::Present(1);
        let object = HistoryReference::Present(2);
        let participant = participant();
        let cast = Arc::new(HistoryMove {
            to: Some(HistoryZone::Stack),
            cast_names: [Some(CardNameId::from_index(7)), None],
            ..participant.clone()
        });
        let moved = HistoryFactKind::Moved {
            object: Some(actor),
            change: cast.clone(),
        };
        assert_eq!(fact_kind(&moved, &players), Ok(()));
        let plain = Arc::new(participant);
        for (actor_face, object_face, expected) in [
            (plain.clone(), plain.clone(), Ok(())),
            (cast.clone(), plain.clone(), Err(HistoryError::Fact)),
            (plain, cast, Err(HistoryError::Fact)),
        ] {
            let observed = StreamHistoryObservation {
                flow: HistoryFlowHandle(1),
                turn: HistoryTurnHandle(1),
                kind: HistoryObservationKind::Paired {
                    act: PairAct::Damages,
                    actor,
                    object,
                    actor_face: actor_face.clone(),
                    object_face: object_face.clone(),
                },
            };
            assert_eq!(observation(&observed, &players), expected);
            let fact = HistoryFactKind::Paired {
                act: PairAct::Damages,
                actor,
                object,
                actor_face,
                object_face,
            };
            assert_eq!(fact_kind(&fact, &players), expected);
        }
    }
}
