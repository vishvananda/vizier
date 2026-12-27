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
    AbilityInstanceId, CauseRef, CopyState, DesignationState, GameInt, MagicEventKind,
    ObjectReference, ObjectRole, PaymentRecord, RulesSource, StackAbilityKind, StackAbilityState,
    StackChoices, ZoneChangeRequest,
};

/// The changes that run before the spell `object` enters: the sacrifices of
/// its entry, then its operations. With them, the +1/+1 counters that the
/// results of its operations give.
pub(super) fn before_spell_entry(
    engine: &MagicEngine,
    object: ObjectId,
    controller: PlayerId,
    copy: Option<&CopyState>,
    sacrificed: &[ZoneChangeRequest],
) -> Result<(Vec<InitialMutation>, GameInt), EngineFault> {
    let mut changes = Vec::new();
    if !sacrificed.is_empty() {
        changes.push(InitialMutation::ZoneChanges(sacrificed.to_vec()));
    }
    if super::face_down_cast::is_face_down(engine, object) {
        return Ok((changes, GameInt::ZERO));
    }
    let definition = engine
        .card_definition(object)
        .ok_or(EngineFault::SpellDefinition)?;
    let abilities = copy.map_or_else(
        || super::modal_dfc_entry::abilities_for_entry(engine, object, definition),
        |copy| copy.copiable.abilities.to_vec(),
    );
    changes.extend(mutations(engine, object, object, controller, &abilities)?);
    let results = super::entry_results::run(engine, object, controller, &abilities)?;
    changes.extend(results.changes);
    Ok((changes, results.counters))
}

/// One play of a land, before it is committed.
pub(super) struct LandPlay<'a> {
    pub(super) card: ObjectId,
    pub(super) player: PlayerId,
    pub(super) face: Option<FaceDefId>,
    pub(super) designations: &'a [DesignationState],
    pub(super) copy: Option<&'a CopyState>,
}

/// The operations of a land play and the events of its entry after them.
pub(super) struct LandEntry {
    pub(super) operations: Vec<InitialMutation>,
    pub(super) entry: Vec<MagicEventKind>,
}

/// `None` when the land has no operation, or cannot enter after them.
/// `resolver` is the object whose resolution plays the land, or the card
/// itself. `earlier` happens before the operations.
pub(super) fn land_entry(
    engine: &MagicEngine,
    cause: CauseRef,
    resolver: ObjectId,
    play: &LandPlay<'_>,
    earlier: &[InitialMutation],
) -> Result<Option<LandEntry>, EngineFault> {
    let query = engine.rules_query();
    let abilities = match play.copy {
        Some(copy) => std::borrow::Cow::Borrowed(copy.copiable.abilities.as_slice()),
        None => query.land_entry_abilities(play.card, play.player, play.face)?,
    };
    let operations = mutations(engine, resolver, play.card, play.player, &abilities)?;
    if operations.is_empty() {
        return Ok(None);
    }
    let (state, _) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Object(ObjectReference::Live(resolver)),
        cause,
        earlier.iter().chain(&operations).cloned().collect(),
    )?;
    let mut after = engine.clone();
    after.state = state;
    Ok(super::land_play_permission::entry_events(
        &after,
        play.player,
        play.card,
        play.face,
        play.designations.to_vec(),
        play.copy,
    )?
    .map(|entry| LandEntry { operations, entry }))
}

/// Play a land from a hand or another zone at the usual time, after its
/// operations, in one command. `None` when it has none.
pub(super) fn play_land(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    play: &LandPlay<'_>,
) -> Result<Option<MagicOutcome>, EngineFault> {
    let cause = CauseRef::Command(meta.command_id);
    let Some(mut land) = land_entry(engine, cause, play.card, play, &[])? else {
        return Ok(None);
    };
    land.entry.push(engine.reset_priority_mutation(meta.player));
    let mut changes = land.operations;
    changes.push(InitialMutation::Events(land.entry));
    Ok(Some(engine.commit_prepared_initial(
        meta,
        RulesSource::Object(ObjectReference::Live(play.card)),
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
        // "If it was kicked, mill four cards": the ability holds only then
        // (rule 614.12).
        if let Some(condition) = definition.programs.condition
            && !super::condition_program::holds_for_entry(
                engine.rules_query(),
                condition,
                entrant,
                controller,
            )?
        {
            continue;
        }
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
