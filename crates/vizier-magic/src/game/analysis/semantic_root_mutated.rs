//! Rebuild every physical component of a public mutated permanent through the
//! shared merge reducer. Synthetic setup does not replay casting or triggers.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{RootBinder, Row, SemanticSetup, SimulationError, setup_error};
use crate::state::MagicCost as _;
use crate::state::{
    CardSubstrate, CastMethod, ComponentArrangement, LockedCost, MagicEventKind, ObjectRole,
    PaymentRecord, RegionPlacement, SpellState, StackChoices, ZoneChangeRequest, ZoneKind,
};
use std::collections::{BTreeMap, VecDeque};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn parts(row: Row<'_>) -> Option<&[crate::SemanticCardRepresentation]> {
    match &row.representation.known()?.substrate {
        CardSubstrate::Components {
            arrangement: ComponentArrangement::Mutated { parts, .. },
            ..
        } => Some(parts),
        CardSubstrate::Components {
            arrangement:
                ComponentArrangement::Single { .. }
                | ComponentArrangement::Merged { .. }
                | ComponentArrangement::Melded { .. },
            ..
        }
        | CardSubstrate::Opaque { .. }
        | CardSubstrate::Token { .. }
        | CardSubstrate::Virtual { .. } => None,
    }
}

pub(super) fn restore(
    setup: &mut SemanticSetup,
    row: Row<'_>,
    target: ObjectId,
    witnesses: &mut BTreeMap<PlayerId, VecDeque<ObjectId>>,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let Some(parts) = parts(row) else {
        return Ok(());
    };
    if row.permanent.is_none()
        || parts.len() < 2
        || parts.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
    {
        return Err(SimulationError::InvalidObservation);
    }
    for part in &parts[1..] {
        let witness = witnesses
            .get_mut(&row.owner)
            .and_then(VecDeque::pop_front)
            .ok_or(SimulationError::InvalidObservation)?;
        let engine = setup.engine();
        if engine.card_definition(witness) != part.card_definition() || part.copy.is_some() {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let choices = StackChoices::default();
        let role = ObjectRole::Spell(vizier_core::Shared::new(SpellState {
            controller: row.owner,
            cast_from: engine.location(ZoneKind::Library, Some(row.owner)),
            cast_via: CastMethod::Normal,
            program: engine.spell_program_with_choices(witness, &choices),
            choices,
            cost: LockedCost::mana(Vec::new()),
            payment: PaymentRecord {
                payments: Vec::new(),
            },
            cast_event: engine.state.next_event,
        }));
        let batch = engine
            .construction_batch(&[ZoneChangeRequest::move_to(
                witness,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Stack, None),
                RegionPlacement::Top,
                role,
            )])
            .map_err(|_| SimulationError::Construction)?;
        let spell = batch.transitions[0].successors[0].object.id;
        setup
            .stage(vec![MagicEventKind::ZoneChanged(batch)])
            .map_err(setup_error)?;
        let before = setup
            .engine()
            .rules_query()
            .object(spell)
            .and_then(|object| object.representation.card_like())
            .ok_or(SimulationError::Construction)?
            .face
            .clone();
        if before != part.face {
            setup
                .stage(vec![MagicEventKind::FaceStateChanged {
                    object: spell,
                    before,
                    after: part.face.clone(),
                }])
                .map_err(setup_error)?;
        }
        let batch = setup
            .engine()
            .construction_batch(&[ZoneChangeRequest::retire(spell)])
            .map_err(|_| SimulationError::Construction)?;
        setup
            .stage(vec![MagicEventKind::ObjectsMerged {
                target,
                over: false,
                spell: batch,
            }])
            .map_err(setup_error)?;
    }
    // All semantic component identities are local to this record. The merge
    // supplied real independent components; compare the complete recorded
    // arrangement using a one-to-one renaming, including mutation count.
    let actual = setup
        .engine()
        .rules_query()
        .object(target)
        .and_then(|object| object.representation.card_like())
        .ok_or(SimulationError::Construction)?;
    let mut components = BTreeMap::new();
    let expected = row
        .representation
        .known()
        .ok_or(SimulationError::InvalidObservation)?;
    let binder = std::cell::RefCell::new(binder);
    let mapped = expected.try_map_references(
        |reference| crate::SemanticEffectBinder::object(*binder.borrow_mut(), reference),
        |component| {
            if let Some(mapped) = components.get(component) {
                return Ok(*mapped);
            }
            let index = components.len();
            let next = actual
                .components()
                .get(index)
                .copied()
                .ok_or(SimulationError::InvalidObservation)?;
            Ok(*components.entry(*component).or_insert(next))
        },
        |time| crate::SemanticEffectBinder::timestamp(*binder.borrow_mut(), *time),
        |event| crate::SemanticEffectBinder::event(*binder.borrow_mut(), *event),
    )?;
    if mapped != *actual {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}
