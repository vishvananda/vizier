//! "As this enters, ...": an operation that runs before the permanent is on
//! the battlefield (rules 614.1c and 614.12).
//!
//! The replacement program of such an ability is a resolution program that
//! makes no choice. Its changes are planned like those of an ability of the
//! entering object and go ahead of the entry in the same command.

use vizier_content_magic::{AbilityDefId, FaceDefId};
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::command::{InitialMutation, InitialPlan, initial_mutations};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    AbilityInstanceId, CauseRef, CopyState, DesignationState, MagicEventKind, ObjectReference,
    ObjectRole, PaymentRecord, RulesSource, StackAbilityKind, StackAbilityState, StackChoices,
    ZoneChangeRequest,
};

/// The changes that run before the spell `object` enters: the sacrifices of
/// its entry, then its operations.
pub(super) fn before_spell_entry(
    engine: &MagicEngine,
    object: ObjectId,
    controller: PlayerId,
    copy: Option<&CopyState>,
    sacrificed: &[ZoneChangeRequest],
) -> Result<Vec<InitialMutation>, EngineFault> {
    let mut changes = Vec::new();
    if !sacrificed.is_empty() {
        changes.push(InitialMutation::ZoneChanges(sacrificed.to_vec()));
    }
    if super::face_down_cast::is_face_down(engine, object) {
        return Ok(changes);
    }
    let definition = engine
        .card_definition(object)
        .ok_or(EngineFault::SpellDefinition)?;
    let abilities = copy.map_or_else(
        || super::modal_dfc_entry::abilities_for_entry(engine, object, definition),
        |copy| copy.copiable.abilities.to_vec(),
    );
    changes.extend(mutations(engine, object, object, controller, &abilities)?);
    Ok(changes)
}

/// Play the land `object` after its operations, in one command. `None` when it
/// has none.
pub(super) fn play_land(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    face: Option<FaceDefId>,
    designations: &[DesignationState],
    copy: Option<&CopyState>,
) -> Result<Option<MagicOutcome>, EngineFault> {
    let abilities = match copy {
        Some(copy) => copy.copiable.abilities.to_vec(),
        None => engine
            .rules_query()
            .land_entry_abilities(object, meta.player, face)?,
    };
    let mut changes = mutations(engine, object, object, meta.player, &abilities)?;
    if changes.is_empty() {
        return Ok(None);
    }
    let source = RulesSource::Object(ObjectReference::Live(object));
    let (state, _) = engine.preview_initial_mutations(
        &engine.state,
        source.clone(),
        CauseRef::Command(meta.command_id),
        changes.clone(),
    )?;
    let mut after = engine.clone();
    after.state = state;
    let Some(mut events) = super::land_play_permission::entry_events(
        &after,
        meta.player,
        object,
        face,
        designations.to_vec(),
        copy,
    )?
    else {
        return Ok(None);
    };
    events.push(engine.reset_priority_mutation(meta.player));
    changes.push(InitialMutation::Events(events));
    Ok(Some(engine.commit_prepared_initial(
        meta,
        source,
        InitialPlan {
            lifelink: Vec::new(),
            mutations: changes,
            mana_activations: Vec::new(),
        },
        None,
    )))
}

/// The changes of every operation of `abilities`, in printed order. Each
/// reads the game as it was before the first. `resolver` is the object whose
/// resolution brings `entrant` onto the battlefield.
pub(super) fn mutations(
    engine: &MagicEngine,
    resolver: ObjectId,
    entrant: ObjectId,
    controller: PlayerId,
    abilities: &[AbilityDefId],
) -> Result<Vec<InitialMutation>, EngineFault> {
    let mut result = Vec::new();
    for (definition, program) in engine.pack.entry_operation_programs(abilities) {
        let ability = StackAbilityState {
            is_copy: false,
            instance: AbilityInstanceId(0),
            owner: controller,
            controller,
            kind: StackAbilityKind::Activated,
            definition: definition.id,
            source: ObjectReference::Live(entrant),
            captured: Vec::new(),
            program,
            choices: StackChoices {
                times_kicked: times_kicked(engine, entrant),
                ..StackChoices::default()
            },
            activation_cost: None,
            source_tap_epoch: None,
            source_control_epoch: None,
            payment: PaymentRecord {
                payments: Vec::new(),
            },
            created_by: EventSeq(0),
        };
        let effects = super::triggers::stack_effects(
            engine.rules_query(),
            &ability,
            definition,
            true,
            None,
            &ability.choices,
        )?;
        // A land play has no object on the stack: the card stands for it, and
        // the marker of its resolution is removed below.
        let plan = super::triggers::plan_evaluated_chunk(
            engine,
            &ObjectReference::Live(resolver),
            &ability,
            effects,
            false,
        )?;
        result.extend(initial_mutations(plan).mutations);
    }
    // The entry states itself that its object resolves.
    for mutation in &mut result {
        if let InitialMutation::Events(events) = mutation {
            events.retain(|event| !matches!(event, MagicEventKind::StackResolvingChanged { .. }));
        }
    }
    result.retain(
        |mutation| !matches!(mutation, InitialMutation::Events(events) if events.is_empty()),
    );
    Ok(result)
}

/// How often the spell that enters was kicked (rule 702.33e).
fn times_kicked(engine: &MagicEngine, entrant: ObjectId) -> u32 {
    if let Some(ObjectRole::Spell(spell)) =
        engine.state.objects().get(entrant).map(|state| &state.role)
    {
        spell.choices.times_kicked
    } else {
        0
    }
}
