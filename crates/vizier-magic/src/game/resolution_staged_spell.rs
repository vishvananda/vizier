//! Ability-owned sacrifice, object-choice, and payment stages for spells.

use vizier_content_magic::{AbilityDefinition, ResolutionPaymentOutcome};
use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::payment::ManaSourcePaymentPlan;
use super::resolve::{StagedSpellPrelude, start_resolving};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    GameInt, LastKnownId, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement,
    RulesSource, SpellState, StackChoices, ZoneChangeRequest, ZoneKind,
};

#[path = "resolution_staged_spell_queries.rs"]
mod queries;
pub(in crate::game) use queries::evaluate_program;
pub(super) use queries::{
    current_object_choice, current_payment_choices, payment_selection_revealed, requirements,
    sacrifice_choice,
};
use queries::{
    dynamic_payment_amount, has_staging, object_choice, sacrifice_candidates, search_candidates,
    spell_and_ability, spell_player,
};

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &SpellState,
    ability: &AbilityDefinition,
) -> Option<MagicOutcome> {
    if let Some(outcome) =
        super::resolution_object_set_choice::begin_spell(engine, meta, stack_object, spell, ability)
    {
        return Some(outcome);
    }
    if let Some(hosts) = super::aura_reattachment::candidates(
        engine.rules_query(),
        ability,
        spell.controller,
        &ObjectReference::Live(stack_object),
        &spell.choices,
    ) {
        return Some(if hosts.is_empty() {
            engine.resolve_program_spell(meta, stack_object, spell, Vec::new())
        } else {
            engine.suspend_spell_resolution_for_object_choice(
                meta,
                stack_object,
                spell.controller,
                hosts,
            )
        });
    }
    if !has_staging(ability) {
        return None;
    }
    if !spell.choices.ordered_objects.is_empty() {
        return Some(faulted(EngineFault::InvalidInFlightCursor));
    }
    let Some(sacrifice) = ability.resolution_sacrifice.as_ref() else {
        return Some(faulted(EngineFault::AbilityDefinition));
    };
    let Some((chooser, candidates)) = sacrifice_candidates(engine.rules_query(), spell, sacrifice)
    else {
        return Some(faulted(EngineFault::AbilityDefinition));
    };
    if candidates.is_empty() {
        return Some(finish_without_effects(engine, meta, stack_object, spell));
    }
    Some(engine.suspend_spell_resolution_for_object_choice(meta, stack_object, chooser, candidates))
}

pub(super) fn begin_pending(engine: &mut MagicEngine, meta: MagicCommandMeta) -> bool {
    if engine.in_flight.is_some() {
        return false;
    }
    let Some(stack_object) = engine.active_flow().stack.live_resolving() else {
        return false;
    };
    let Some((spell, ability)) = spell_and_ability(engine.rules_query(), stack_object) else {
        return false;
    };
    match spell.choices.ordered_objects.as_slice() {
        [ObjectReference::LastKnown(_)] => {
            let Some((chooser, candidates)) = object_choice(engine.rules_query(), &spell, &ability)
            else {
                return false;
            };
            if candidates.is_empty() {
                return false;
            }
            let mut meta = meta;
            meta.base_revision = engine.state.revision;
            let _ = engine.suspend_spell_resolution_for_object_choice(
                meta,
                stack_object,
                chooser,
                candidates,
            );
            engine.in_flight.is_some()
        }
        [ObjectReference::LastKnown(_), ObjectReference::Live(_)] => {
            let Some(amount) =
                dynamic_payment_amount(engine.rules_query(), &ability, &spell.choices)
            else {
                return false;
            };
            if amount == GameInt::ZERO {
                return false;
            }
            let Some(player) = ability
                .resolution_payment
                .as_ref()
                .and_then(|payment| spell_player(engine.rules_query(), &spell, payment.payer))
            else {
                return false;
            };
            let mut meta = meta;
            meta.base_revision = engine.state.revision;
            let Ok(in_flight) = super::in_flight::InFlightAction::for_spell_resolution_payment(
                &engine.state,
                meta,
                stack_object,
                player,
                spell.choices,
            ) else {
                return false;
            };
            engine.in_flight = Some(in_flight);
            engine.in_flight.is_some()
        }
        _ => false,
    }
}

pub(super) fn current_sacrifice_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    let query = engine.rules_query();
    let cursor = engine.in_flight.as_ref()?;
    if cursor.address != query.address() {
        return None;
    }
    let (chooser, candidates) = sacrifice_choice(query, stack_object)?;
    (cursor.decision_player == chooser).then_some(candidates)
}

pub(super) fn finish_sacrifice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: ObjectId,
) -> MagicOutcome {
    let Some((spell, ability)) = spell_and_ability(engine.rules_query(), stack_object) else {
        return faulted(EngineFault::StackObject);
    };
    let Some(sacrifice) = ability.resolution_sacrifice.as_ref() else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let Some((_, candidates)) = sacrifice_candidates(engine.rules_query(), &spell, sacrifice)
    else {
        return faulted(EngineFault::AbilityDefinition);
    };
    if !candidates.contains(&selected) {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let Some(owner) = engine.owner(selected) else {
        return faulted(EngineFault::CreatureOwner);
    };
    let request = ZoneChangeRequest::move_to(
        selected,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Graveyard, Some(owner)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_reason(crate::state::ZoneMoveReason::Sacrifice);
    let Some(last_known) = u32::try_from(engine.state.last_known.len())
        .ok()
        .map(LastKnownId::from_index)
    else {
        return faulted(EngineFault::ZoneChange);
    };
    let before = spell.choices.clone();
    let mut after = before.clone();
    after
        .ordered_objects
        .push(ObjectReference::LastKnown(last_known));
    let choice_event = MagicEventKind::StackChoicesChanged {
        object: stack_object,
        before: Box::new(before),
        after: Box::new(after.clone()),
    };
    let mut staged_spell = spell.clone();
    staged_spell.choices = after;
    let Some((_, candidates)) = search_candidates(engine.rules_query(), &staged_spell, &ability)
    else {
        return faulted(EngineFault::AbilityDefinition);
    };
    if candidates.is_empty() {
        // No search result was selected. Evaluate the empty selection, not the
        // sacrifice snapshot that this same transaction has yet to create.
        return finish_program(
            engine,
            meta,
            stack_object,
            &spell,
            &ability,
            ability.programs.resolution,
            StagedSpellPrelude {
                mutations: vec![choice_event],
                zone_change_batches: vec![vec![request]],
                ..StagedSpellPrelude::default()
            },
        );
    }
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: vec![start_resolving(engine, stack_object), choice_event],
            before_zone_change_batches: vec![vec![request]],
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: Vec::new(),
            post_zone_change_library_edits: Vec::new(),
            after: Vec::new(),
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}

pub(super) fn finish_object_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    let Some((spell, ability)) = spell_and_ability(engine.rules_query(), stack_object) else {
        return faulted(EngineFault::StackObject);
    };
    let Some((chooser, candidates, optional)) =
        current_object_choice(engine.rules_query(), stack_object)
    else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let Some(selected) = selected else {
        if !optional {
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        return finish_program(
            engine,
            meta,
            stack_object,
            &spell,
            &ability,
            ability.programs.resolution,
            StagedSpellPrelude::default(),
        );
    };
    if !candidates.contains(&selected) {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    if vizier_content_magic::aura_reattachment::host_policy(engine.pack.catalog(), &ability)
        .is_some()
    {
        let mut selected_spell = spell;
        selected_spell.choices.ordered_objects = vec![ObjectReference::Live(selected)];
        let effects = match evaluate_program(
            engine.rules_query(),
            stack_object,
            &selected_spell,
            &ability,
            selected_spell.program,
        ) {
            Ok(effects) => effects,
            Err(error) => return faulted(error),
        };
        return engine.resolve_program_spell(meta, stack_object, &selected_spell, effects);
    }
    let before = spell.choices.clone();
    let mut after = before.clone();
    after.ordered_objects.push(ObjectReference::Live(selected));
    let choice_event = MagicEventKind::StackChoicesChanged {
        object: stack_object,
        before: Box::new(before),
        after: Box::new(after.clone()),
    };
    let mut mutations = vec![choice_event];
    if ability
        .resolution_object_choice
        .as_ref()
        .is_some_and(|choice| choice.reveal)
    {
        let viewers = engine.participating_players();
        match super::knowledge::objects_mutations(
            engine.rules_query(),
            &RulesSource::Object(ObjectReference::Live(stack_object)),
            &viewers,
            &[selected],
        ) {
            Ok(mut reveal) => mutations.append(&mut reveal),
            Err(error) => return faulted(error),
        }
    }
    let mut staged_spell = spell.clone();
    staged_spell.choices = after;
    let Some(amount) =
        dynamic_payment_amount(engine.rules_query(), &ability, &staged_spell.choices)
    else {
        return faulted(EngineFault::AbilityDefinition);
    };
    if amount == GameInt::ZERO {
        return finish_program(
            engine,
            meta,
            stack_object,
            &staged_spell,
            &ability,
            ability.programs.resolution,
            StagedSpellPrelude {
                mutations,
                ..StagedSpellPrelude::default()
            },
        );
    }
    if ability
        .resolution_object_choice
        .as_ref()
        .is_some_and(|choice| !choice.reveal)
    {
        let mut viewers = vec![chooser];
        viewers.extend(
            engine
                .decision_authority(chooser)
                .filter(|authority| *authority != chooser),
        );
        match super::knowledge::objects_mutations_with(
            engine.rules_query(),
            &RulesSource::Object(ObjectReference::Live(stack_object)),
            &viewers,
            &[selected],
            &super::knowledge::ObjectKnowledgeSpec::SELECTED_POSITION,
        ) {
            Ok(mut knowledge) => mutations.append(&mut knowledge),
            Err(error) => return faulted(error),
        }
    }
    engine.commit(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        mutations,
    )
}

pub(super) fn finish_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    stack_object: ObjectId,
    choices: &StackChoices,
    sources: &[ManaAbilityActivation],
) -> MagicOutcome {
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        value.address != engine.state.active_flow_address()
            || !value.matches_resume_meta(meta)
            || value.decision_player != decision_player
            || value.subject != super::in_flight::InFlightSubject::ResolutionSpell(stack_object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let boundary_meta = suspended.as_ref().expect("validated staged payment").meta;
    let Some((payer, requirements)) = requirements(engine.rules_query(), stack_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::AbilityDefinition);
    };
    let Some((spell, _)) = spell_and_ability(engine.rules_query(), stack_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::StackObject);
    };
    if payer != decision_player || choices != &spell.choices {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(player_state) = engine.player(decision_player) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::UnknownPlayer);
    };
    let before_mana = player_state.mana.clone();
    let unlimited = engine.unlimited_mana_for(decision_player);
    // Only the floating mana the payer chose is spent, with what the
    // chosen sources make; the rest stays in the pool.
    let crate::game::mana_floating::Floating {
        chosen: floating_chosen,
        kept: floating_kept,
    } = engine.floating_for(suspended.as_ref(), decision_player);
    let mut payable_mana = floating_chosen;
    let special_sources = suspended
        .as_ref()
        .map_or(&[][..], |value| value.activated_special_mana.as_slice());
    let subject = super::in_flight::InFlightSubject::ResolutionSpell(stack_object);
    let source_plan = match engine.source_activation_plan_for_subject(
        decision_player,
        subject,
        sources,
        special_sources,
        suspended.as_ref().map(|cursor| &cursor.source_mana_rewards),
        &mut payable_mana,
    ) {
        Ok(plan) => plan,
        Err(code) => {
            engine.in_flight = suspended;
            return rejected(code);
        }
    };
    let permissions = engine.mana_spend_permissions_for_subject(decision_player, subject);
    let Some(spent) = super::mana::spend_mana(
        &payable_mana,
        &requirements,
        &super::mana::ManaSpendKind::Other,
        &permissions,
        unlimited,
    ) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::CannotPay);
    };
    let mana_change = MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player: decision_player,
        before: before_mana,
        after: floating_kept.into_iter().chain(spent.remaining).collect(),
    };
    super::mana_damage::retain_cursor(engine, &source_plan.mana_activations, suspended.as_ref());
    let outcome = finish_payment(
        engine,
        boundary_meta,
        stack_object,
        ResolutionPaymentOutcome::Paid,
        source_plan,
        Some(mana_change),
    );
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

pub(super) fn finish_declined(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
) -> MagicOutcome {
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        value.address != engine.state.active_flow_address()
            || !value.matches_resume_meta(meta)
            || value.subject != super::in_flight::InFlightSubject::ResolutionSpell(stack_object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let boundary_meta = suspended.as_ref().expect("validated staged payment").meta;
    let outcome = finish_payment(
        engine,
        boundary_meta,
        stack_object,
        ResolutionPaymentOutcome::Declined,
        ManaSourcePaymentPlan::default(),
        None,
    );
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

fn finish_payment(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    outcome: ResolutionPaymentOutcome,
    source_plan: ManaSourcePaymentPlan,
    mana_change: Option<MagicEventKind>,
) -> MagicOutcome {
    let Some((spell, ability)) = spell_and_ability(engine.rules_query(), stack_object) else {
        return faulted(EngineFault::StackObject);
    };
    let Some(payment) = ability.resolution_payment.as_ref() else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let program = if payment.effect_on == outcome {
        ability.programs.resolution
    } else {
        payment.alternate_program
    };
    finish_program(
        engine,
        meta,
        stack_object,
        &spell,
        &ability,
        program,
        StagedSpellPrelude {
            mutations: source_plan.mutations,
            zone_change_batches: source_plan.zone_change_batches,
            mana_change,
            mana_activations: source_plan.mana_activations,
        },
    )
}

fn finish_without_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &SpellState,
) -> MagicOutcome {
    engine.resolve_staged_program_spell(
        meta,
        stack_object,
        spell,
        Vec::new(),
        StagedSpellPrelude::default(),
    )
}

pub(super) fn finish_program(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &SpellState,
    ability: &AbilityDefinition,
    program: Option<vizier_content_magic::ProgramId>,
    prelude: StagedSpellPrelude,
) -> MagicOutcome {
    let effects = match program {
        Some(program) => {
            match evaluate_program(engine.rules_query(), stack_object, spell, ability, program) {
                Ok(effects) => effects,
                Err(error) => return faulted(error),
            }
        }
        None => Vec::new(),
    };
    engine.resolve_staged_program_spell(meta, stack_object, spell, effects, prelude)
}
