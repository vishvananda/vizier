//! The shared resolution of CR 701.47 for every printed Army type.

use vizier_content_magic::TokenDefId;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::command::faulted;
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    GameInt, MagicEventKind, ObjectReference, ObjectRole, SpellState, TargetRef, ZoneKind,
};

use super::chosen_object_sequence as sequence;
pub(super) use sequence::{
    finish_choice_tail as finish_amass_tail, finish_prefix, has_choice_tail as has_amass_tail,
};

fn armies(engine: &MagicEngine, player: PlayerId) -> Result<Vec<ObjectId>, EngineFault> {
    let army = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Army")
        .ok_or(EngineFault::Characteristics)?;
    let mut candidates = Vec::new();
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(state) = engine.state.objects().get(*object) else {
            continue;
        };
        if !matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            || engine.controller(*object) != Some(player)
        {
            continue;
        }
        let current = engine
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if is_army(engine, &current, army) {
            candidates.push(*object);
        }
    }
    candidates.sort_unstable();
    Ok(candidates)
}

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    controller: PlayerId,
    (amount, subtype, instructed): (u16, &str, Option<ObjectId>),
) -> Result<(), EngineFault> {
    if source.controller != controller {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let candidates = armies(engine, controller)?;
    // An earlier selection instruction or the resolution object choice.
    let selected = instructed.or(source.chosen_object);
    if candidates.is_empty() {
        if selected.is_some() {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        return create_army(engine, source, sink, amount, subtype);
    }
    let chosen = chosen_army(&candidates, selected).ok_or(EngineFault::InvalidResolutionEffect)?;
    super::source_counter::change_target(
        engine,
        &TargetRef::Object(chosen),
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        i64::from(amount),
        sink.mutations,
    )?;
    let effect_id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    sink.mutations.push(
        super::effect_creation::change_card_types_mutation(
            engine,
            effect_id,
            super::effect_creation::ContinuousEffectContext {
                color_words: None,
                source_object: &source.source,
                duration_source: &source.source,
                controller,
                provenance_program: source.program,
            },
            chosen,
            [None; 4],
            Some(subtype),
            vizier_content_magic::CardTypeChangeMode::RetainExisting,
        )?
        .ok_or(EngineFault::Characteristics)?,
    );
    Ok(())
}

fn chosen_army(candidates: &[ObjectId], selected: Option<ObjectId>) -> Option<ObjectId> {
    selected
        .or_else(|| (candidates.len() == 1).then(|| candidates[0]))
        .filter(|chosen| candidates.contains(chosen))
}

/// An amass spell's committed selection identifies one public controlled Army.
/// This grant comes from its pinned resolution producer, not an additional
/// cost or the visibility of an arbitrary selected card.
pub(super) fn public_spell_selection(
    engine: &MagicEngine,
    definition: &vizier_content_magic::AbilityDefinition,
    choices: &crate::state::StackChoices,
    controller: PlayerId,
) -> bool {
    let Some(choice) = &definition.resolution_object_choice else {
        return false;
    };
    let [selected] = choices.ordered_objects.as_slice() else {
        return false;
    };
    if choice.minimum != 1
        || choice.maximum != 1
        || choice.chooser != vizier_content_magic::TriggerPlayer::AbilityController
        || choice.source_player != vizier_content_magic::TriggerPlayer::AbilityController
        || !definition
            .programs
            .resolution
            .and_then(|id| engine.pack.catalog().program(id))
            .is_some_and(|program| {
                super::program_action::contains(&program.operations, ActionKind::Amass)
            })
    {
        return false;
    }
    let query = engine.rules_query();
    let (state, characteristics) = match selected {
        ObjectReference::Live(object) => {
            let Some(state) = query.object(*object) else {
                return false;
            };
            if state.location.container.is_some()
                || query
                    .active_game()
                    .regions
                    .get(state.location.region)
                    .is_none_or(|region| {
                        region.visibility != crate::state::VisibilityPolicy::Public
                    })
            {
                return false;
            }
            let Ok(characteristics) = query.current_characteristics(*object) else {
                return false;
            };
            (state, characteristics)
        }
        ObjectReference::LastKnown(id) => {
            let Some(snapshot) = query.last_known(*id) else {
                return false;
            };
            if snapshot.visibility != crate::state::VisibilityScope::Public {
                return false;
            }
            (&snapshot.object, (*snapshot.characteristics).clone())
        }
    };
    matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        && characteristics.controller == Some(controller)
        && engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for("Army")
            .is_some_and(|army| is_army(engine, &characteristics, army))
}

fn is_army(
    engine: &MagicEngine,
    characteristics: &crate::state::CurrentCharacteristics,
    army: vizier_content_magic::SubtypeId,
) -> bool {
    engine
        .pack
        .creature_type()
        .is_some_and(|creature| characteristics.type_line.card_types.contains(&creature))
        && characteristics.type_line.subtypes.contains(&army)
}

fn create_army(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    amount: u16,
    subtype: &str,
) -> Result<(), EngineFault> {
    let catalog = engine.pack.catalog();
    let army = catalog
        .registries
        .subtypes
        .id_for("Army")
        .ok_or(EngineFault::AbilityDefinition)?;
    let subtype = catalog
        .registries
        .subtypes
        .id_for(subtype)
        .ok_or(EngineFault::AbilityDefinition)?;
    let mut definitions = source.token_definitions.iter().copied().filter(|id| {
        catalog.token(*id).is_some_and(|token| {
            token.type_line.subtypes.contains(&army) && token.type_line.subtypes.contains(&subtype)
        })
    });
    let definition: TokenDefId = definitions.next().ok_or(EngineFault::AbilityDefinition)?;
    // Two instructions of one ability that amass the same type name the same
    // token twice.
    if definitions.any(|other| other != definition) {
        return Err(EngineFault::AbilityDefinition);
    }
    let mut created = super::token_creation::plan_after(
        engine,
        &source.source,
        source.controller,
        definition,
        1,
        sink.mutations,
    )?;
    // The counters go on an Army creature that the player controls then. A
    // token that was created in place of the Army can be none (rule 701.47a).
    let mut made = None;
    for event in &created {
        let MagicEventKind::ObjectCreated { object, .. } = event else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let query = engine.rules_query();
        if made.is_none()
            && query.with_prospective_created_permanent(object, |query, id| {
                let current = query
                    .current_characteristics(id)
                    .map_err(|_| EngineFault::Characteristics)?;
                Ok(is_army(engine, &current, army))
            })?
        {
            // The token can enter with counters of this kind already.
            let held = object
                .counters
                .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
                .copied()
                .unwrap_or(GameInt::ZERO);
            made = Some((object.id, held));
        }
    }
    sink.mutations.append(&mut created);
    // Amass 0 still makes the Army (rule 701.47a).
    if let Some((token_id, held)) = made
        && amount > 0
    {
        sink.mutations.push(MagicEventKind::ObjectCounterChanged {
            object: token_id,
            kind: super::PLUS_ONE_PLUS_ONE_COUNTER,
            before: held,
            after: held
                .checked_add(GameInt::from(i64::from(amount)))
                .map_err(|_| EngineFault::ProgramEvaluation)?,
            by: None,
        });
    }
    Ok(())
}

pub(super) fn current_spell_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    let spell = engine.state.objects().get(stack_object).and_then(|state| {
        let ObjectRole::Spell(spell) = &state.role else {
            return None;
        };
        Some(spell)
    })?;
    let ability = engine.spell_ability(stack_object)?;
    let program = engine.pack.catalog().program(spell.program)?;
    if ability.resolution_object_choice.is_none()
        || !super::program_action::contains(&program.operations, ActionKind::Amass)
        || !spell.choices.ordered_objects.is_empty()
    {
        return None;
    }
    armies(engine, spell.controller).ok()
}

pub(super) fn begin_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &SpellState,
) -> Option<MagicOutcome> {
    let ability = engine.spell_ability(stack_object)?;
    let queries = super::query::AbilityTargetQueries {
        observation: crate::game::query::TargetObservation::default(),
        query: engine.rules_query(),
        ability: ability.id,
        groups: &ability.targets,
        choices: &spell.choices,
        source_controller: spell.controller,
        source: ObjectReference::Live(stack_object),
        variables: Some(&spell.choices.variables),
        settled: None,
    };
    if queries.all_selected_targets_illegal() {
        return None;
    }
    if sequence::has_relocation_prefix(engine, stack_object) {
        return Some(sequence::begin_prefix(engine, meta, stack_object, spell));
    }
    if has_amass_tail(engine, stack_object) {
        return None;
    }
    let candidates = current_spell_candidates(engine, stack_object)?;
    (!candidates.is_empty()).then(|| {
        engine.suspend_spell_resolution_for_object_choice(
            meta,
            stack_object,
            spell.controller,
            candidates,
        )
    })
}

pub(super) fn finish_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: ObjectId,
) -> MagicOutcome {
    if !current_spell_candidates(engine, stack_object)
        .is_some_and(|candidates| candidates.contains(&selected))
    {
        return faulted(EngineFault::InvalidResolutionEffect);
    }
    let Some(state) = engine.state.objects().get(stack_object) else {
        return faulted(EngineFault::StackObject);
    };
    let ObjectRole::Spell(mut spell) = state.role.clone() else {
        return faulted(EngineFault::StackObject);
    };
    let Some(ability) = engine.spell_ability(stack_object).cloned() else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let before = spell.choices.clone();
    spell
        .choices
        .ordered_objects
        .push(ObjectReference::Live(selected));
    let mutation = MagicEventKind::StackChoicesChanged {
        object: stack_object,
        before: Box::new(before),
        after: Box::new(spell.choices.clone()),
    };
    if has_amass_tail(engine, stack_object)
        && engine.active_flow().stack.live_resolving() == Some(stack_object)
    {
        return finish_amass_tail(engine, meta, stack_object, &spell, vec![mutation]);
    }
    // With one Army no question is asked and the cursor runs such a program.
    // It runs it after the question too.
    if engine
        .pack
        .catalog()
        .program(spell.program)
        .is_some_and(super::resolution_evaluation::handles)
    {
        return super::resolution_evaluation::begin_after_spell_object(
            engine,
            meta,
            stack_object,
            selected,
        );
    }
    super::resolution_staged_spell::finish_program(
        engine,
        meta,
        stack_object,
        &spell,
        &ability,
        ability.programs.resolution,
        super::resolve::StagedSpellPrelude {
            mutations: vec![mutation],
            ..super::resolve::StagedSpellPrelude::default()
        },
    )
}

#[cfg(test)]
pub(super) fn assert_amass_selection_requires_a_controlled_army() {
    let first = ObjectId::from_parts(2, 1);
    let second = ObjectId::from_parts(3, 1);
    let outsider = ObjectId::from_parts(4, 1);
    assert_eq!(chosen_army(&[], None), None);
    assert_eq!(chosen_army(&[first], None), Some(first));
    assert_eq!(chosen_army(&[first, second], None), None);
    assert_eq!(chosen_army(&[first, second], Some(second)), Some(second));
    assert_eq!(chosen_army(&[first, second], Some(outsider)), None);
}
