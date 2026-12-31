//! Canonical constructors for copied card values and stack spell copies.
use super::MagicEngine;
use crate::state::MagicCost as _;
use crate::state::{
    CardLikeRepresentation, CardSubstrate, CastMethod, CopyState, LockedCost, ObjectProvenance,
    ObjectReference, ObjectRole, ObjectState, PaymentRecord, Representation, SpellState,
    StackChoices, VirtualObjectKind, ZoneKind,
};
use std::collections::BTreeMap;
use vizier_content_magic::{ColorSet, TokenDefId};
use vizier_core::{ObjectId, PlayerId};
pub(super) fn create(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    copy: ObjectId,
    mut choices: StackChoices,
    replacement_colors: Option<ColorSet>,
) -> Option<ObjectState> {
    let source_object = engine.rules_query().reference_object(source)?;
    if let ObjectRole::StackAbility(ability) = &source_object.role {
        let mut ability = ability.as_ref().clone();
        ability.choices = choices;
        ability.is_copy = true;
        ability.instance = super::activation::ability_instance(copy);
        ability.owner = controller;
        ability.controller = controller;
        ability.source_control_epoch = super::effect_creation::source_control::announcement_epoch(
            engine.rules_query(),
            ability.program,
            &ability.source,
            controller,
        );
        ability.created_by = engine.state.next_event;
        match &mut ability.kind {
            crate::state::StackAbilityKind::Triggered { trigger }
            | crate::state::StackAbilityKind::ReflexiveTriggered { trigger } => {
                *trigger = engine.state.next_trigger;
            }
            crate::state::StackAbilityKind::Activated => {}
        }
        return Some(super::stack_object::ability(&engine.state, copy, ability));
    }
    let ObjectRole::Spell(target_spell) = &source_object.role else {
        return None;
    };
    let mut object = card_copy(engine, source, controller, copy)?;
    if let Some(colors) = replacement_colors {
        let Representation::CardLike(card) = &mut object.representation else {
            return None;
        };
        card.copy.as_mut()?.copiable.colors = colors;
    }
    choices.set_main_phase_caster(None);
    choices.held_as_cast = false;
    choices.cast_outside_sorcery_timing = crate::state::CastTiming::Sorcery;
    let stack = engine.location(ZoneKind::Stack, None);
    let mut cost = spell_copy_cost(&choices);
    super::compleated::copy(&target_spell.cost, &mut cost);
    object.location = stack;
    object.role = ObjectRole::Spell(vizier_core::Shared::new(SpellState {
        controller,
        cast_from: stack,
        cast_via: CastMethod::Copy,
        program: target_spell.program,
        choices,
        cost,
        payment: PaymentRecord {
            payments: Vec::new(),
        },
        cast_event: engine.state.next_event,
    }));
    Some(object)
}

/// Copies that one event batch creates take successive trigger occurrences:
/// each copy of a triggered ability has its own.
pub(super) fn number_occurrence(object: &mut ObjectState, earlier: usize) -> Option<()> {
    if let ObjectRole::StackAbility(ability) = &mut object.role {
        match &mut ability.kind {
            crate::state::StackAbilityKind::Triggered { trigger }
            | crate::state::StackAbilityKind::ReflexiveTriggered { trigger } => {
                trigger.0 = trigger.0.checked_add(u64::try_from(earlier).ok()?)?;
            }
            crate::state::StackAbilityKind::Activated => {}
        }
    }
    Some(())
}

/// The exceptions of a copy of a spell become part of its copiable values
/// (rule 707.9a). Only a card-like copy has them.
pub(super) fn apply_exceptions(
    engine: &MagicEngine,
    object: &mut ObjectState,
    definition: TokenDefId,
) -> Option<()> {
    let catalog = engine.pack.catalog();
    let token = catalog.token(definition)?;
    let Representation::CardLike(card) = &mut object.representation else {
        return None;
    };
    let values = &mut card.copy.as_mut()?.copiable;
    super::token_creation::copy_characteristics::apply_changes(
        values,
        token,
        catalog,
        &engine.characteristic_rules,
    )
    .ok()
}

/// A copy retains the announced variables and has no casting costs.
pub(in crate::game) fn spell_copy_cost(choices: &StackChoices) -> LockedCost {
    let mut cost = LockedCost::mana(Vec::new());
    cost.chosen_variables.clone_from(&choices.variables);
    cost
}

pub(super) fn card_copy(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    copy: ObjectId,
) -> Option<ObjectState> {
    let source_object = engine.rules_query().reference_object(source)?;
    let copiable = crate::state::copiable_values_for_object(
        source_object,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
    .ok()?;
    let card = source_object.representation.card_like()?;
    let definition = card.card_definition()?;
    let face = card.face.clone();
    let timestamp = engine.state.next_timestamp;
    let event = engine.state.next_event;
    Some(ObjectState {
        id: copy,
        game: engine.state.active_game_id(),
        location: engine.location(ZoneKind::Exile, None),
        representation: Representation::CardLike(CardLikeRepresentation {
            substrate: CardSubstrate::Virtual {
                definition,
                owner: controller,
                kind: VirtualObjectKind::SpellCopy,
                created_by: event,
            },
            face,
            copy: Some(Box::new(CopyState {
                copiable,
                copied_from: source.clone(),
                creator: super::object_provenance::creator_of_copy(engine, source),
                established_at: timestamp,
                beneath: Vec::new(),
                other_face: None,
                other_face_nonmodal: false,
            })),
        }),
        role: ObjectRole::ZoneCard,
        keyword_counter_stamps: None,
        counters: BTreeMap::new(),
        designations: crate::state::SharedDesignationSet::new(),
        provenance: ObjectProvenance::created(copy, event),
        created_at: timestamp,
        entered_location_at: timestamp,
    })
}
