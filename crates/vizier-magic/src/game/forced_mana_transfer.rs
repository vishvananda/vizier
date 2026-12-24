use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::resolve::{start_resolving, stop_resolving};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation, PendingManaAbilityDecision,
};
use crate::state::{
    MagicEventKind, ManaExpiry, ManaKind, ManaUnit, ObjectReference, ObjectRole, RulesSource,
    TargetRef,
};

struct Context {
    controller: PlayerId,
    target: PlayerId,
    maximum: u16,
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    target: &TargetRef,
    maximum: u16,
) -> MagicOutcome {
    let TargetRef::Player(player) = *target else {
        return faulted(EngineFault::UnsupportedTeamTarget);
    };
    let Some(context) = current(engine, spell_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if context.target != player || context.maximum != maximum {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let lands = match eligible_lands(engine, player, maximum) {
        Ok(lands) => lands,
        Err(error) => return faulted(error),
    };
    if lands.is_empty() {
        return finish(engine, meta, spell_object, player, &[]);
    }
    let in_flight = match InFlightAction::for_spell_resolution_mana_ability_choice(
        &engine.state,
        meta,
        spell_object,
        player,
        lands,
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(in_flight);
    continue_choices(engine, meta, spell_object, player)
}

/// The target chooses which land to activate next, even when each land
/// currently offers just one free ability. Starting from a different land
/// can change which abilities are available for the rest of the instruction.
fn continue_choices(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell: ObjectId,
    player: PlayerId,
) -> MagicOutcome {
    if let Some(decision) = pending(engine) {
        return MagicOutcome::SuspendedManaAbility(decision);
    }
    let selected = engine
        .in_flight
        .as_ref()
        .map(|value| value.activated_mana_abilities.clone())
        .unwrap_or_default();
    finish(engine, meta, spell, player, &selected)
}

pub(super) fn pending(engine: &MagicEngine) -> Option<PendingManaAbilityDecision> {
    let in_flight = engine.in_flight.as_ref()?;
    let InFlightStage::ManaAbilityChoice { lands } = &in_flight.stage else {
        return None;
    };
    let InFlightSubject::ResolutionSpell(spell) = in_flight.subject else {
        return None;
    };
    let context = current(engine, spell)?;
    let sources = candidates(
        engine,
        context.target,
        lands,
        &in_flight.activated_mana_abilities,
    )?;
    let authority = engine.decision_authority(context.target)?;
    (!sources.is_empty()).then_some(PendingManaAbilityDecision {
        id: in_flight.decision,
        player: context.target,
        authority,
        spell,
        expected_revision: in_flight.decision_revision,
        sources,
    })
}

pub(super) fn validate_in_flight(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Result<(), EngineFault> {
    let InFlightStage::ManaAbilityChoice { lands } = &in_flight.stage else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let InFlightSubject::ResolutionSpell(spell) = in_flight.subject else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let context = current(engine, spell).ok_or(EngineFault::InvalidInFlightCursor)?;
    if context.target != in_flight.decision_player
        || eligible_lands(engine, context.target, context.maximum)? != *lands
        || !in_flight.activated_special_mana.is_empty()
        || in_flight
            .activated_mana_abilities
            .iter()
            .any(|activation| !lands.contains(&activation.source))
    {
        return Err(EngineFault::InvalidInFlightSources);
    }
    let available = engine.structurally_available_mana_abilities(context.target);
    let mut mana = engine
        .player(context.target)
        .ok_or(EngineFault::InvalidInFlightSources)?
        .mana
        .clone();
    engine
        .source_activation_plan(
            context.target,
            &available,
            &in_flight.activated_mana_abilities,
            &mut mana,
        )
        .map_err(|_| EngineFault::InvalidInFlightSources)?;
    Ok(())
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: &MagicCommand,
) -> MagicOutcome {
    let (decision_id, decision_revision, activation) = match command {
        MagicCommand::ChooseManaAbility {
            decision_id,
            decision_revision,
            activation,
        } => (*decision_id, *decision_revision, *activation),
        _ => return faulted(EngineFault::DecisionRouting),
    };
    let key = engine.resume_key(meta, command);
    let Some(stored) = engine.idempotency.get(&key).cloned() else {
        return rejected(CommandRejection::NoPendingCommand);
    };
    if stored.has_resume(meta, command) {
        return stored.outcome;
    }
    let Some(pending_decision) = pending(engine) else {
        return rejected(CommandRejection::IllegalManaAbilityDecision);
    };
    let valid = engine.validate_meta(meta).is_ok()
        && pending_decision.player == meta.player
        && pending_decision.id == decision_id
        && pending_decision.expected_revision == decision_revision
        && pending_decision.sources.contains(&activation)
        && engine.in_flight.as_ref().is_some_and(|value| {
            value.matches_resume_meta(meta) && value.validate_fence_in(engine).is_ok()
        });
    if !valid {
        return rejected(CommandRejection::IllegalManaAbilityDecision);
    }
    let Some(mut in_flight) = engine.in_flight.take() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    if in_flight.record_forced_mana_ability(activation).is_err() {
        engine.in_flight = Some(in_flight);
        return rejected(CommandRejection::IllegalManaAbilityDecision);
    }
    let spell = pending_decision.spell;
    engine.in_flight = Some(in_flight);
    let outcome = continue_choices(engine, meta, spell, pending_decision.player);
    engine.record_resumed_outcome(key, meta, command.clone(), outcome)
}

fn eligible_lands(
    engine: &MagicEngine,
    player: PlayerId,
    maximum: u16,
) -> Result<Vec<ObjectId>, EngineFault> {
    let land = engine
        .pack
        .land_type()
        .ok_or(EngineFault::Characteristics)?;
    let mut lands = Vec::new();
    for activation in engine.structurally_available_mana_abilities(player) {
        // A card that no one controls is not a land of the player.
        if lands.contains(&activation.source) || engine.controller(activation.source).is_none() {
            continue;
        }
        let current = engine
            .current_characteristics(activation.source)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.type_line.card_types.contains(&land) {
            lands.push(activation.source);
        }
    }
    if lands.len() > usize::from(maximum) {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(lands)
}

fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
    lands: &[ObjectId],
    selected: &[ManaAbilityActivation],
) -> Option<Vec<ManaAbilityActivation>> {
    let available = engine.structurally_available_mana_abilities(player);
    let mut mana = engine.player(player)?.mana.clone();
    engine
        .source_activation_plan(player, &available, selected, &mut mana)
        .ok()?;
    let permissions = engine.mana_spend_permissions(player);
    let unlimited = engine.unlimited_mana_for(player);
    Some(
        available
            .into_iter()
            .filter(|activation| lands.contains(&activation.source))
            .filter(|activation| {
                !selected
                    .iter()
                    .any(|chosen| chosen.source == activation.source)
            })
            .filter(|activation| engine.mana_units(*activation).is_some())
            .filter(|activation| {
                engine
                    .mana_activation_requirements(*activation)
                    .and_then(|requirements| {
                        super::mana::spend_mana(
                            &mana,
                            &requirements,
                            &engine.mana_spend_kind_for_activation_source(activation.source),
                            &permissions,
                            unlimited,
                        )
                    })
                    .is_some()
            })
            .collect(),
    )
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    target: PlayerId,
    selected: &[ManaAbilityActivation],
) -> MagicOutcome {
    let suspended = engine.in_flight.take();
    let Some(context) = current(engine, spell_object) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalManaAbilityDecision);
    };
    if context.target != target {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalManaAbilityDecision);
    }
    let available = engine.structurally_available_mana_abilities(target);
    let mut target_pool = match engine.player(target) {
        Some(player) => player.mana.clone(),
        None => return faulted(EngineFault::SpellController),
    };
    let mut source_plan =
        match engine.source_activation_plan(target, &available, selected, &mut target_pool) {
            Ok(plan) => plan,
            Err(code) => {
                engine.in_flight = suspended;
                return rejected(code);
            }
        };
    let Some(owner) = engine.owner(spell_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::SpellOwner);
    };
    let middle = match pool_mutations(
        engine,
        spell_object,
        context.controller,
        target,
        &target_pool,
    ) {
        Ok(value) => value,
        Err(error) => {
            engine.in_flight = suspended;
            return faulted(error);
        }
    };
    let stack_exit = match super::adventure_layout::resolved_spell_move(
        engine.rules_query(),
        spell_object,
        owner,
    ) {
        Ok(request) => request,
        Err(error) => {
            engine.in_flight = suspended;
            return faulted(error);
        }
    };
    super::mana_damage::retain_cursor(engine, &source_plan.mana_activations, suspended.as_ref());
    let mut before = vec![start_resolving(engine, spell_object)];
    before.append(&mut source_plan.mutations);
    let outcome = engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(spell_object)),
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before,
            before_zone_change_batches: source_plan.zone_change_batches,
            middle,
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: vec![vec![stack_exit]],
            post_zone_change_library_edits: Vec::new(),
            after: vec![stop_resolving(engine, spell_object)],
            mana_activations: source_plan.mana_activations,
        },
        engine.priority_starter(),
    );
    if !outcome.accepted_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

fn pool_mutations(
    engine: &MagicEngine,
    spell: ObjectId,
    controller: PlayerId,
    target: PlayerId,
    lost: &[ManaUnit],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let transferred = transferred_units(engine, spell, lost)?;
    let target_before = engine
        .player(target)
        .ok_or(EngineFault::SpellController)?
        .mana
        .clone();
    if controller == target {
        return Ok((target_before != transferred)
            .then_some(MagicEventKind::ManaChanged {
                game: engine.state.active_game_id(),
                player: target,
                before: target_before,
                after: transferred,
            })
            .into_iter()
            .collect());
    }
    let controller_before = engine
        .player(controller)
        .ok_or(EngineFault::SpellController)?
        .mana
        .clone();
    let mut controller_after = controller_before.clone();
    controller_after.extend(transferred);
    let mut mutations = Vec::new();
    if !target_before.is_empty() {
        mutations.push(MagicEventKind::ManaChanged {
            game: engine.state.active_game_id(),
            player: target,
            before: target_before,
            after: Vec::new(),
        });
    }
    if controller_after != controller_before {
        mutations.push(MagicEventKind::ManaChanged {
            game: engine.state.active_game_id(),
            player: controller,
            before: controller_before,
            after: controller_after,
        });
    }
    Ok(mutations)
}

fn transferred_units(
    engine: &MagicEngine,
    spell: ObjectId,
    lost: &[ManaUnit],
) -> Result<Vec<ManaUnit>, EngineFault> {
    let mut result = Vec::new();
    for kind in [
        ManaKind::White,
        ManaKind::Blue,
        ManaKind::Black,
        ManaKind::Red,
        ManaKind::Green,
        ManaKind::Colorless,
    ] {
        let amount = lost
            .iter()
            .filter(|unit| unit.kind == kind)
            .try_fold(0_i64, |total, unit| total.checked_add(unit.amount.get()))
            .ok_or(EngineFault::ProgramEvaluation)?;
        if amount == 0 {
            continue;
        }
        result.push(ManaUnit {
            kind,
            amount: CheckedI64::new(amount),
            source: ObjectReference::Live(spell),
            produced_by: engine.state.next_event,
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        });
    }
    Ok(result)
}

pub(super) fn is_current(engine: &MagicEngine, spell_object: ObjectId) -> bool {
    current(engine, spell_object).is_some()
}

fn current(engine: &MagicEngine, spell_object: ObjectId) -> Option<Context> {
    let object = engine.state.objects().get(spell_object)?;
    let ObjectRole::Spell(spell) = &object.role else {
        return None;
    };
    let program = engine.pack.catalog().program(spell.program)?;
    let maximum = super::program_action::item_bound(
        &program.operations,
        ActionKind::ForceLandManaAbilitiesAndTransferPool,
    )?;
    let TargetRef::Player(target) = *spell.choices.targets().next()? else {
        return None;
    };
    Some(Context {
        controller: spell.controller,
        target,
        maximum,
    })
}
