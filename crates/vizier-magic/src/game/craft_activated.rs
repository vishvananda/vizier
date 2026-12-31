//! A granted ability is identified by its donor incarnation, not just its definition.
use super::{AbilityActivation, MagicEngine};
use crate::state::{
    CharacteristicError, CharacteristicRules, DesignationKindId, DesignationOccurrenceId,
    DesignationState, Duration, MagicEventKind, MagicState, ObjectReference, RulesSource,
    TurnIdRef, TypedValue,
};
use vizier_content_magic::{AbilityDefId, AbilityDefinition, DefinitionCatalog, StaticOperation};
use vizier_core::ObjectId;

pub(in crate::game) const USED: DesignationKindId = DesignationKindId(27);

/// The abilities of a once-each-turn collection with the object of each.
type Collection = fn(
    &MagicState,
    &DefinitionCatalog,
    &CharacteristicRules,
    ObjectId,
) -> Result<Vec<(AbilityDefId, ObjectReference)>, CharacteristicError>;

fn donor(
    engine: &MagicEngine,
    activation: AbilityActivation,
    ability: &AbilityDefinition,
) -> Option<ObjectReference> {
    let source = activation.source;
    let current = engine.characteristic_query().derive_shared(source).ok()?;
    let collection = current
        .abilities
        .iter()
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(|part| engine.pack.catalog().program(part.program))
        .find_map(
            |program| match vizier_content_magic::decode_static_operation(program) {
                Ok(StaticOperation::GrantActivatedAbilitiesFromCraftedExile) => {
                    Some(crate::state::craft::granted_abilities as Collection)
                }
                Ok(StaticOperation::GrantActivatedAbilitiesFromSet {
                    once_each_turn: true,
                    ..
                }) => Some(crate::state::characteristics::lent_once as Collection),
                _ => None,
            },
        )?;
    let intrinsic = super::effective_ability_identity::intrinsic_ability_ids(
        engine.pack.catalog(),
        &engine.state.active_object(source)?.representation,
    )?;
    let definitions = super::effective_ability_identity::with_effective_ordinals(
        engine.pack.catalog(),
        &current.abilities,
        &intrinsic,
    )?;
    let position = definitions
        .filter(|(ordinal, definition)| {
            definition.id == ability.id
                && !(intrinsic.contains(&definition.id) && *ordinal == definition.ordinal)
        })
        .position(|(ordinal, _)| ordinal == activation.ability_ordinal)?;
    collection(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        source,
    )
    .ok()?
    .into_iter()
    .filter(|(id, _)| *id == ability.id)
    .nth(position)
    .map(|(_, donor)| donor)
}

pub(super) fn available(
    engine: &MagicEngine,
    activation: AbilityActivation,
    ability: &AbilityDefinition,
) -> bool {
    let Some(host) = engine.state.active_object(activation.source) else {
        return true;
    };
    if !host.designations.iter().any(|d| d.kind == USED) {
        return true;
    }
    let Some(donor) = donor(engine, activation, ability) else {
        return true;
    };
    !host.designations.iter().any(|designation| {
        designation.kind == USED
            && designation.source == RulesSource::Object(donor.clone())
            && designation.value == TypedValue::AbilityDefinition(ability.id)
    })
}

pub(super) fn append(
    engine: &MagicEngine,
    activation: AbilityActivation,
    ability: &AbilityDefinition,
    mutations: &mut Vec<MagicEventKind>,
) {
    let Some(donor) = donor(engine, activation, ability) else {
        return;
    };
    let Some(host) = engine.state.active_object(activation.source) else {
        return;
    };
    let before = mutations
        .iter()
        .rev()
        .find_map(|event| match event {
            MagicEventKind::ObjectDesignationsChanged { object, after, .. }
                if *object == activation.source =>
            {
                Some(after)
            }
            _ => None,
        })
        .unwrap_or(&host.designations)
        .clone();
    let mut after = before.clone();
    let mut id = DesignationOccurrenceId(engine.state.next_transaction.0);
    while after.iter().any(|designation| designation.id == id) {
        id.0 = id.0.wrapping_add(1);
    }
    after.push(DesignationState {
        id,
        kind: USED,
        slot: 0,
        value: TypedValue::AbilityDefinition(ability.id),
        source: RulesSource::Object(donor),
        created_at: engine.state.next_timestamp,
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
    });
    mutations.push(MagicEventKind::ObjectDesignationsChanged {
        object: activation.source,
        before,
        after,
    });
}
