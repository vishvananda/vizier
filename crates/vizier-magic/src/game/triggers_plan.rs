use super::super::evaluator::CoreActionEffect;
use super::super::evaluator::RuntimeQueries;
use super::super::library_search;
use super::super::trigger_damage;
use super::{
    AbilityDefinition, BoundaryPlan, ChosenDestructionOutputs, EngineFault, MagicCommandMeta,
    MagicEngine, MagicEventKind, MagicState, ObjectId, ObjectReference, ProgramEffect,
    ResolutionContext, RulesSource, StackAbilityState, StackEffectCommit, basic_effect,
    expand_random_outcomes, marked_land_mutations, next_effect_ids, push_chosen_destruction,
    push_copy_mutation, repeated_optional_destruction, stack_effects, start_resolving,
};
use crate::game::core_action_plan::{self, CoreActionSink, CoreActionSource};
use crate::state::{
    ArrivalControlLoss, ConditionalZoneMovePlan, DamageRecipient, EffectId, EvaluatedProposal,
    TargetRef, ZoneChangeRequest, ZoneKind,
};

#[path = "triggers_plan_finalize.rs"]
mod finalize;

pub(in crate::game) fn plan_evaluated_chunk(
    engine: &MagicEngine,
    object: &ObjectReference,
    ability: &StackAbilityState,
    effects: Vec<ProgramEffect>,
    finalize: bool,
) -> Result<BoundaryPlan, EngineFault> {
    let (random_mutations, effects) = expand_random_outcomes(engine, ability, effects)?;
    let commit = engine.plan_ability_effects(
        object,
        ability,
        ResolutionContext {
            applies: true,
            program: None,
            finalize,
            choices: crate::state::StackChoices::default(),
            optional_destruction_choice: super::OptionalDestructionChoice::NoDecision,
            source_plan: crate::game::payment::ManaSourcePaymentPlan::default(),
            payment_change: Vec::new(),
            progress_change: None,
            zone_change_requests: Vec::new(),
            payment_zone_changes: Vec::new(),
        },
        EvaluatedEffects {
            effects,
            random_mutations,
        },
    )?;
    super::stack_effect_boundary_plan(engine, object, commit)
        .map_err(|_| EngineFault::InvalidResolutionEffect)
}

pub(super) struct EvaluatedEffects {
    pub(super) effects: Vec<ProgramEffect>,
    pub(super) random_mutations: Vec<MagicEventKind>,
}

pub(super) fn payment_preview(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    context: &mut ResolutionContext,
    definition: &AbilityDefinition,
) -> Result<Option<MagicState>, EngineFault> {
    if context.payment_zone_changes.is_empty()
        && context.payment_change.is_empty()
        && context.source_plan.mutations.is_empty()
        && context.source_plan.zone_change_batches.is_empty()
    {
        return Ok(None);
    }
    let reference = engine
        .rules_query()
        .resolution_reference(object)
        .ok_or(EngineFault::StackObject)?;
    let (state, events) = engine.preview_boundary_prefix_events(
        meta,
        RulesSource::Object(reference),
        payment_plan(engine, object, context)?,
    )?;
    crate::game::resolution_object_payment::record_performed_count(
        definition,
        &context.payment_zone_changes,
        &events,
        &mut context.choices,
    )?;
    Ok(Some(state))
}

/// The mutations of a resolution payment alone, before the effects.
pub(super) fn payment_plan(
    engine: &MagicEngine,
    object: ObjectId,
    context: &ResolutionContext,
) -> Result<BoundaryPlan, EngineFault> {
    let reference = engine
        .rules_query()
        .resolution_reference(object)
        .ok_or(EngineFault::StackObject)?;
    let mut before = (engine.active_flow().stack.resolving.as_ref() != Some(&reference))
        .then(|| start_resolving(engine, object))
        .into_iter()
        .collect::<Vec<_>>();
    before.extend(context.source_plan.mutations.iter().cloned());
    let (payment_before, payment_after) =
        crate::game::collect_evidence::payment_events(context.payment_change.clone());
    Ok(BoundaryPlan {
        lifelink: None,
        reveal_grants: Vec::new(),
        payment_prefix: Vec::new(),
        before,
        before_zone_change_batches: context.source_plan.zone_change_batches.clone(),
        middle: payment_before,
        middle_zone_change_batches: crate::game::collect_evidence::batches(
            engine,
            object,
            context.payment_zone_changes.clone(),
        ),
        post_middle: payment_after,
        conditional_zone_moves: Vec::new(),
        library_edits: Vec::new(),
        ordered_draws: Vec::new(),
        draws: Vec::new(),
        random_discards: Vec::new(),
        zone_change_batches: Vec::new(),
        post_zone_change_library_edits: Vec::new(),
        after: Vec::new(),
        mana_activations: context.source_plan.mana_activations.clone(),
    })
}

pub(in crate::game) fn payment_prefix(
    engine: &MagicEngine,
    object: ObjectId,
    context: super::ResolutionPaymentContext,
) -> Result<BoundaryPlan, EngineFault> {
    let reference = engine
        .rules_query()
        .resolution_reference(object)
        .ok_or(EngineFault::StackObject)?;
    let mut source_plan = context.source_plan;
    let mut before = (engine.active_flow().stack.resolving.as_ref() != Some(&reference))
        .then(|| start_resolving(engine, object))
        .into_iter()
        .collect::<Vec<_>>();
    before.append(&mut source_plan.mutations);
    let (payment_before, payment_after) =
        crate::game::collect_evidence::payment_events(context.payment_change);
    Ok(BoundaryPlan {
        before,
        before_zone_change_batches: source_plan.zone_change_batches,
        middle: payment_before,
        post_middle: payment_after,
        middle_zone_change_batches: crate::game::collect_evidence::batches(
            engine,
            object,
            context.zone_change_requests,
        ),
        mana_activations: source_plan.mana_activations,
        random_discards: source_plan.random_discards,
        ..BoundaryPlan::default()
    })
}

impl MagicEngine {
    pub(super) fn evaluate_ability_effects(
        &self,
        ability: &StackAbilityState,
        definition: &AbilityDefinition,
        context: &ResolutionContext,
    ) -> Result<EvaluatedEffects, EngineFault> {
        let effects = stack_effects(
            self.rules_query(),
            ability,
            definition,
            context.applies,
            context.program,
            &context.choices,
        )?;
        let (random_mutations, mut effects) = expand_random_outcomes(self, ability, effects)?;
        // A continuous effect of a chosen mode takes the programs of that
        // mode, which the resolution program names.
        if definition.mode_choice.is_some() {
            let program = context.program.unwrap_or_else(|| {
                super::selected_resolution_program(definition, ability, &context.choices)
            });
            for effect in &mut effects {
                if let ProgramEffect::CreateContinuousEffect { resolution, .. }
                | ProgramEffect::EntryContinuousEffect { resolution, .. }
                | ProgramEffect::AttachmentContinuousEffect { resolution, .. } = effect
                {
                    resolution.get_or_insert(program);
                }
            }
        }
        Ok(EvaluatedEffects {
            effects,
            random_mutations,
        })
    }

    pub(super) fn plan_ability_effects(
        &self,
        object: &ObjectReference,
        ability: &StackAbilityState,
        context: ResolutionContext,
        evaluated: EvaluatedEffects,
    ) -> Result<StackEffectCommit, EngineFault> {
        let (mut effects, random_mutations) = (evaluated.effects, evaluated.random_mutations);
        let repeat = repeated_optional_destruction(&effects, context.optional_destruction_choice);
        let (mut source_plan, payment_change) = (context.source_plan, context.payment_change);
        let choices = &context.choices;
        let mut before_requests = Vec::new();
        let mut effect_ids = next_effect_ids(self, &effects)?;
        let mut reveal_grants = Vec::new();
        let mut arrivals = Vec::new();
        let mut mutations = random_mutations;
        mutations.extend(context.progress_change);
        let (mut after, mut recipients, mut conditional_zone_moves) =
            (Vec::new(), Vec::new(), Vec::new());
        let (mut draws, mut random_discards, mut source_assignments) =
            (Vec::new(), Vec::new(), Vec::new());
        let (mut library_edits, mut requests) = (Vec::new(), context.zone_change_requests);
        random_discards.append(&mut source_plan.random_discards);
        let mut turn_after = self.active_flow().turn.clone();
        if plan_returned_object_watcher(
            self,
            ability,
            &effects,
            &mut effect_ids,
            &mut conditional_zone_moves,
        )? {
            effects.clear();
        }
        for effect in effects {
            if plan_preliminary_effect(
                self,
                ability,
                &effect,
                &mut mutations,
                &mut reveal_grants,
                &mut recipients,
                &mut draws,
            )? {
                continue;
            }
            if plan_linked_exile_effect(
                self,
                ability,
                &effect,
                &mut effect_ids,
                &mut mutations,
                (&mut conditional_zone_moves, &mut requests),
            )? {
                continue;
            }
            if let Some(created) = plan_token_creation(self, ability, &effect, &mutations)? {
                super::super::token_creation::append_planned(&mut mutations, &effect, created);
                continue;
            }
            if plan_sacrificed_effect(self, ability, &effect, &mut recipients, &mut requests)? {
                continue;
            }
            match effect {
                ProgramEffect::Fight { first, second } => {
                    mutations.extend(super::super::fight::fought(self, &first, &second));
                    source_assignments.extend(super::super::fight::assignments(
                        self.rules_query(),
                        &first,
                        &second,
                    )?);
                }
                ProgramEffect::DamageFromEach(proposal) => {
                    self.rules_query()
                        .plan_damage_from_each(&proposal, &mut source_assignments)?;
                }
                ProgramEffect::CoreAction(action @ CoreActionEffect::SearchRegion { .. }) => {
                    append_library_search(
                        self,
                        ability,
                        &action,
                        (&context.choices.ordered_objects, &mut requests, &mut after),
                    )?;
                }
                ProgramEffect::CoreAction(action) => core_action_plan::plan(
                    self,
                    &CoreActionSource::for_ability(self, object, ability, &source_plan, choices),
                    &action,
                    &mut CoreActionSink {
                        mutations: &mut mutations,
                        requests: &mut requests,
                        random_discards: &mut random_discards,
                        conditional_zone_moves: &mut conditional_zone_moves,
                        library_edits: &mut library_edits,
                        effect_ids: &mut effect_ids,
                        turn_after: &mut turn_after,
                        before_requests: Some(&mut before_requests),
                        after: Some(&mut after),
                    },
                )?,
                effect @ ProgramEffect::BecomeCopyOfTarget { .. } => {
                    push_copy_mutation(self, ability, effect, &mut mutations)?;
                }
                ProgramEffect::Destroy {
                    selection,
                    regeneration_allowed,
                } => {
                    let mut destruction = self.destruction_plan(selection, regeneration_allowed)?;
                    mutations.append(&mut destruction.mutations);
                    requests.append(&mut destruction.requests);
                }
                effect @ ProgramEffect::DestroySourceThenDamageControllerIfDestroyed { .. } => {
                    plan_destroy_source_then_damage_controller_if_destroyed(
                        self,
                        ability,
                        effect,
                        &mut mutations,
                        &mut recipients,
                        &mut requests,
                    )?;
                }
                ProgramEffect::ChooseAndDestroyOneObject {
                    player: _,
                    candidates,
                    regeneration_allowed,
                    optional,
                } => push_chosen_destruction(
                    self,
                    &candidates,
                    regeneration_allowed,
                    optional,
                    context.optional_destruction_choice,
                    repeat,
                    &mut ChosenDestructionOutputs {
                        mutations: &mut mutations,
                        requests: &mut requests,
                    },
                )?,
                ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(movement)) => {
                    push_zone_move(
                        self,
                        ability,
                        &arrivals,
                        &movement,
                        &mut after,
                        &mut requests,
                    )?;
                }
                ProgramEffect::Proposal(EvaluatedProposal::ZoneMoveBatch { moves }) => {
                    let mut moved = super::super::entry_effects::plan_batch(
                        self.rules_query(),
                        &arrivals,
                        moves,
                    )?;
                    super::super::zone_move::mark_mills(self, Some(ability.program), &mut moved)?;
                    requests.append(&mut moved);
                }
                effect @ ProgramEffect::EntryContinuousEffect { .. } => push_entry_effect(
                    self,
                    object,
                    ability,
                    effect,
                    &mut effect_ids,
                    &mut arrivals,
                    &mut mutations,
                )?,
                effect @ ProgramEffect::ZoneMoveThen { .. } => {
                    super::super::conditional_zone_move::plan_effect(self, &arrivals, &effect)
                        .map(|plan| conditional_zone_moves.extend(plan))?;
                }
                ProgramEffect::PhaseOutUntilSourceLeaves {
                    target,
                    phase_in_tapped,
                } => mutations.extend(super::super::phasing::begin(
                    self,
                    &mut effect_ids,
                    ability,
                    &target,
                    phase_in_tapped,
                )?),
                ProgramEffect::RelocateObject {
                    target,
                    destination,
                    controller,
                    followups,
                } => {
                    let relocation = super::super::zone_move_followups::RelocationPlan {
                        source: ability.source.clone(),
                        program: ability.program,
                        target: &target,
                        destination,
                        controller,
                        followups: &followups,
                        arrivals: &arrivals,
                    };
                    if let Some(plan) =
                        super::super::zone_move_followups::plan(self, &relocation, &mut effect_ids)?
                    {
                        conditional_zone_moves.push(plan);
                    }
                }
                effect @ ProgramEffect::CreateRuleEffect {
                    rule:
                        vizier_rules::CapturedRuleKind::RememberLinkedExilePayment
                        | vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
                    ..
                } => plan_linked_exile_mana(
                    self,
                    ability,
                    effect,
                    &mut effect_ids,
                    &mut mutations,
                    &mut conditional_zone_moves,
                )?,
                ProgramEffect::ChangeSpell(requested) => mutations.extend(plan_spell_change(
                    self,
                    ability,
                    context.program,
                    choices,
                    &mut effect_ids,
                    &requested,
                )?),
                effect if creates_rule_effect(&effect) => {
                    super::super::reflexive_creation::push_created_effect(
                        self,
                        &mut effect_ids,
                        object,
                        ability,
                        effect,
                        &mut mutations,
                    )?;
                }
                effect @ (ProgramEffect::MarkLandWithCounterType { .. }
                | ProgramEffect::ArmCounterCleanup { .. }) => mutations.extend(
                    marked_land_mutations(self, &mut effect_ids, ability, effect)?,
                ),
                _ => return Err(EngineFault::UnsupportedTriggerEffect),
            }
        }
        if context.applies && context.finalize {
            super::super::stored_integer::note_paid_mana_kind(self, ability, &mut mutations)?;
        }
        stage_before_requests(before_requests, &mut mutations, &mut source_plan);
        mutations.extend(super::super::evolve_act::resolved(
            self, ability, &mutations,
        ));
        finalize::mutations(self, turn_after, &mut mutations);
        let damage_source =
            super::super::combat_partition::captured_unblocked_attachment(self, ability)
                .and_then(|attacker| self.rules_query().information_reference(attacker))
                .unwrap_or_else(|| ability.source.clone());
        Ok(StackEffectCommit {
            reveal_grants,
            finalize: context.finalize,
            source_plan,
            payment_change,
            payment_zone_changes: context.payment_zone_changes,
            mutations,
            after,
            damage: trigger_damage::resolve_assignments(
                self,
                &damage_source,
                recipients,
                source_assignments,
            )?,
            draws,
            random_discards,
            requests,
            conditional_zone_moves,
            library_edits,
        })
    }
}

fn plan_returned_object_watcher(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    effects: &[ProgramEffect],
    effect_ids: &mut impl Iterator<Item = EffectId>,
    conditional_zone_moves: &mut Vec<ConditionalZoneMovePlan>,
) -> Result<bool, EngineFault> {
    let [
        ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(movement)),
        ProgramEffect::CreateDelayedTriggeredAbility {
            ability: creator,
            second: false,
            subject,
            duration: vizier_rules::DurationKind::Permanent,
            captures,
        },
    ] = effects
    else {
        return Ok(false);
    };
    let query = engine.rules_query();
    let catalog = query.pack.catalog();
    let definition = catalog
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let program = catalog
        .program(ability.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let Some(watcher) =
        super::super::schedule::returned_object_watcher(catalog, definition, program)
    else {
        return Ok(false);
    };
    if &movement.target != subject
        || movement.controller != ability.controller
        || *creator != definition.id
        || !captures.is_empty()
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let Some(request) = super::super::zone_move::plan_evaluated(query, movement)? else {
        return Ok(true);
    };
    conditional_zone_moves.push(ConditionalZoneMovePlan::BatchWithControlLoss {
        requests: vec![request],
        watcher: ArrivalControlLoss {
            effect: effect_ids.next().ok_or(EngineFault::EffectIdentity)?,
            source: ability.source.clone(),
            controller: movement.controller,
            program: ability.program,
            ability: watcher,
        },
    });
    Ok(true)
}

fn creates_rule_effect(effect: &ProgramEffect) -> bool {
    matches!(
        effect,
        ProgramEffect::CombatShield
            | ProgramEffect::GrantPlay(_)
            | ProgramEffect::CreatePreventionShield { .. }
            | ProgramEffect::CreateSourceDamagePreventionShield
            | ProgramEffect::PreventControllerDamageFromFlyingCreatures
            | ProgramEffect::PreventPlayerDamageFromAttackingCreaturesWithoutFlying { .. }
            | ProgramEffect::CreateContinuousEffect { .. }
            | ProgramEffect::AttachmentContinuousEffect { .. }
            | ProgramEffect::CreateReplacementEffect { .. }
            | ProgramEffect::ReplaceNextGameLoss { .. }
            | ProgramEffect::RestrictObjectUntap { .. }
            | ProgramEffect::ScheduleProgram { .. }
            | ProgramEffect::ProgramForObjectControllerSchedule { .. }
            | ProgramEffect::ScheduleCancellableProgram { .. }
            | ProgramEffect::CreateDelayedTriggeredAbility { .. }
            | ProgramEffect::CreateRuleEffect { .. }
            | ProgramEffect::ForbidDamagePrevention { .. }
            | ProgramEffect::CreateObjectCombatDamagePrevention { .. }
            | ProgramEffect::CreateSourceCombatDamagePrevention { .. }
            | ProgramEffect::CreateObjectDamagePrevention { .. }
            | ProgramEffect::CreateDamageEffect(_)
            | ProgramEffect::CreateDepartureExileReplacement { .. }
            | ProgramEffect::CreateDyingCreatureExileReplacement { .. }
            | ProgramEffect::CreatePreventionPaymentPermission {
                source_only: true,
                ..
            }
            | ProgramEffect::CreateDamageRedirectionToPlayer { .. }
            | ProgramEffect::RedirectAttachedDamageToTarget { .. }
    )
}

fn plan_destroy_source_then_damage_controller_if_destroyed(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
    recipients: &mut Vec<crate::state::DamageRecipient>,
    requests: &mut Vec<crate::state::ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    let ProgramEffect::DestroySourceThenDamageControllerIfDestroyed {
        target,
        controller,
        regeneration_allowed,
        damage,
    } = effect
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let TargetRef::Object(source) = target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    if ability.source != ObjectReference::Live(source) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let mut destruction = engine.destruction_plan(
        super::super::evaluator::DestroySelection::Target(TargetRef::Object(source)),
        regeneration_allowed,
    )?;
    if !destruction.requests.is_empty() {
        super::super::trigger_effect::push_damage(
            engine.rules_query(),
            recipients,
            &TargetRef::Player(controller),
            damage,
        )?;
    }
    mutations.append(&mut destruction.mutations);
    requests.append(&mut destruction.requests);
    Ok(())
}

fn plan_library_search_effect(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    action: &CoreActionEffect,
    chosen: &[ObjectReference],
) -> Result<library_search::AbilitySearchPlan, EngineFault> {
    library_search::plan_ability_search(engine.rules_query(), ability, action, chosen)
}

fn plan_linked_exile_effect(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    effect: &ProgramEffect,
    effect_ids: &mut std::vec::IntoIter<crate::state::EffectId>,
    mutations: &mut Vec<MagicEventKind>,
    sink: (
        &mut Vec<super::super::command::ConditionalZoneMovePlan>,
        &mut Vec<crate::state::ZoneChangeRequest>,
    ),
) -> Result<bool, EngineFault> {
    let (conditional_zone_moves, requests) = sink;
    match effect {
        ProgramEffect::ExileGroupUntilNextEndStep { target } => {
            mutations.extend(super::super::linked_exile::delayed::begin(
                engine, effect_ids, ability, target,
            )?);
        }
        ProgramEffect::ReturnDelayedExileGroup { target } => {
            mutations.extend(super::super::linked_exile::delayed::release(
                engine, target,
            )?);
        }
        ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps {
            target,
            include_attached_auras_and_untap_release,
            require_live_source,
        } => mutations.extend(super::super::linked_exile::begin(
            engine,
            effect_ids,
            ability,
            target,
            *include_attached_auras_and_untap_release,
            *require_live_source,
        )?),
        ProgramEffect::ExileSetUntilSourceLeaves {
            objects,
            until_monarch,
            followup,
        } => {
            mutations.extend(super::super::linked_exile::begin_set(
                engine,
                effect_ids,
                ability,
                objects,
                *until_monarch,
                *followup,
            )?);
        }
        ProgramEffect::ImprintExiledTarget { target } => {
            mutations.extend(super::super::imprint::begin(
                engine, effect_ids, ability, target,
            )?);
        }
        ProgramEffect::Haunt { card, target } => {
            mutations.extend(super::super::haunt::plan(engine, ability, card, target)?);
        }
        ProgramEffect::Champion { source, chosen } => {
            super::super::champion::entry_plan(
                engine,
                effect_ids,
                ability,
                (source, chosen),
                (mutations, conditional_zone_moves),
            )?;
        }
        ProgramEffect::ReturnChampion { .. } => {
            let (ended, returning) = super::super::champion::returning(engine, ability)?;
            mutations.extend(ended);
            requests.extend(returning);
        }
        ProgramEffect::RetainExiledTargetForSource { target } => {
            mutations.extend(super::super::linked_exile::begin_retained(
                engine, effect_ids, ability, target,
            )?);
        }
        ProgramEffect::SacrificeSourceAndReturnLinkedExiles { target } => {
            if let Some(plan) = super::super::linked_exile::sacrifice_and_return_plan(
                engine,
                target,
                ability.controller,
            )? {
                conditional_zone_moves.push(plan);
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn plan_preliminary_effect(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    effect: &ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
    reveal_grants: &mut Vec<Vec<MagicEventKind>>,
    recipients: &mut Vec<crate::state::DamageRecipient>,
    draws: &mut Vec<crate::state::DrawInstruction>,
) -> Result<bool, EngineFault> {
    if let ProgramEffect::AttachSourceToTarget { target } = effect {
        mutations.extend(super::super::attach_object::source_events(
            engine,
            &ability.source,
            target,
        )?);
        return Ok(true);
    }
    let start = mutations.len();
    if super::super::value_effect::plan(
        engine,
        &RulesSource::Object(ability.source.clone()),
        effect,
        mutations,
    )? {
        if matches!(effect, ProgramEffect::RevealObjects { .. }) && start < mutations.len() {
            reveal_grants.push(mutations[start..].to_vec());
        }
        return Ok(true);
    }
    if super::super::combat_effect::plan(engine, effect, mutations)? {
        return Ok(true);
    }
    basic_effect::plan(
        engine,
        ability,
        effect,
        &mut basic_effect::Outputs {
            mutations,
            recipients,
            draws,
        },
    )
}

fn plan_token_creation(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    effect: &ProgramEffect,
    pending: &[MagicEventKind],
) -> Result<Option<Vec<MagicEventKind>>, EngineFault> {
    if matches!(
        effect,
        ProgramEffect::CreateToken { .. }
            | ProgramEffect::Embalm { .. }
            | ProgramEffect::CopyObjectTokens { .. }
            | ProgramEffect::CopyObjectWithBaseStats { .. }
            | ProgramEffect::CreateCopyToken { .. }
            | ProgramEffect::TokenCreationWithSourceAttachment { .. }
            | ProgramEffect::TokenCreationAttached { .. }
            | ProgramEffect::JobSelect { .. }
    ) {
        super::super::token_creation::plan_effect(engine, &ability.source, effect, pending)
            .map(Some)
    } else {
        Ok(None)
    }
}

fn plan_linked_exile_mana(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    effect_ids: &mut std::vec::IntoIter<crate::state::EffectId>,
    mutations: &mut Vec<MagicEventKind>,
    moves: &mut Vec<crate::state::ConditionalZoneMovePlan>,
) -> Result<(), EngineFault> {
    super::super::linked_exile_mana::plan(
        engine.rules_query(),
        ability,
        effect,
        effect_ids,
        mutations,
        moves,
    )
}

fn push_entry_effect(
    engine: &MagicEngine,
    object: &ObjectReference,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    arrivals: &mut Vec<crate::state::EffectState>,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let ProgramEffect::EntryContinuousEffect {
        movement,
        resolution,
        ability: definition,
        duration,
        captures,
    } = effect
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    super::super::entry_effects::plan(
        engine.rules_query(),
        super::super::effect_creation::ContinuousEffectContext::for_stack_ability(
            engine.pack.catalog(),
            object,
            ability,
        ),
        &movement,
        &super::super::effect_creation::ContinuousEffectRequest {
            ability: definition,
            resolution,
            duration,
            captures: &captures,
        },
        effect_ids,
        arrivals,
        mutations,
    )
}

fn push_zone_move(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    arrivals: &[crate::state::EffectState],
    movement: &crate::state::EvaluatedZoneMove,
    after: &mut Vec<MagicEventKind>,
    requests: &mut Vec<crate::state::ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    let request = super::super::entry_effects::plan_move(engine.rules_query(), arrivals, movement)?;
    if let Some(mut request) = request {
        super::super::zone_move::mark_mills(
            engine,
            Some(ability.program),
            std::slice::from_mut(&mut request),
        )?;
        super::super::face_down_cast::push_exiled_card_hand_knowledge(
            engine.rules_query(),
            &request,
            after,
        )?;
        requests.push(request);
    }
    Ok(())
}

fn plan_sacrificed_effect(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    effect: &ProgramEffect,
    recipients: &mut Vec<DamageRecipient>,
    requests: &mut Vec<crate::state::ZoneChangeRequest>,
) -> Result<bool, EngineFault> {
    let ProgramEffect::DealSacrificedCreaturesPowerDamageAndExile {
        target,
        creatures,
        source,
    } = effect
    else {
        return Ok(false);
    };
    plan_sacrificed_creatures_power_damage_and_exile(
        engine, ability, target, creatures, source, recipients, requests,
    )?;
    Ok(true)
}

fn plan_sacrificed_creatures_power_damage_and_exile(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    target: &TargetRef,
    creatures: &[ObjectReference],
    source: &ObjectReference,
    recipients: &mut Vec<DamageRecipient>,
    requests: &mut Vec<crate::state::ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let sacrificed = || creatures.iter().chain(std::iter::once(source));
    let amount = sacrificed().try_fold(0_i64, |total, creature| {
        let power = query
            .object_power(creature)
            .ok_or(EngineFault::ProgramEvaluation)?;
        total
            .checked_add(power)
            .ok_or(EngineFault::ProgramEvaluation)
    })?;
    // CR 107.1b uses signed powers in the sum and floors the resulting damage.
    if let Some(recipient) = engine.damage_recipient(target, amount.max(0))? {
        recipients.push(recipient);
    }
    let mut objects = sacrificed()
        .filter_map(|reference| graveyard_incarnation(query, reference))
        .collect::<Vec<_>>();
    objects.sort_unstable();
    objects.dedup();
    let exile = engine.location(ZoneKind::Exile, None);
    for object in objects {
        if let Some(request) = super::super::zone_move::plan(
            engine,
            &TargetRef::Object(object),
            exile,
            ability.controller,
        )? {
            requests.push(request);
        }
    }
    Ok(())
}

fn graveyard_incarnation(
    query: super::super::query::RulesQuery<'_>,
    reference: &ObjectReference,
) -> Option<ObjectId> {
    use super::super::evaluator::RuntimeLookup;
    let owner = query.reference_owner(reference)?;
    let graveyard = query.location(ZoneKind::Graveyard, Some(owner));
    let RuntimeLookup::Present(ObjectReference::Live(object)) =
        query.immediate_successor_in_region(reference, graveyard)
    else {
        return None;
    };
    Some(object)
}

fn append_library_search(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    action: &CoreActionEffect,
    outputs: (
        &[ObjectReference],
        &mut Vec<ZoneChangeRequest>,
        &mut Vec<MagicEventKind>,
    ),
) -> Result<(), EngineFault> {
    let (ordered, requests, after) = outputs;
    let search = plan_library_search_effect(engine, ability, action, ordered)?;
    requests.extend(search.requests);
    after.extend(search.after);
    Ok(())
}

/// The record of a change that a resolving ability makes to a spell.
fn plan_spell_change(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    program: Option<vizier_content_magic::ProgramId>,
    choices: &crate::state::StackChoices,
    effect_ids: &mut impl Iterator<Item = crate::state::EffectId>,
    requested: &crate::game::spell_change::Requested,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let origin = crate::game::spell_change::Origin {
        source: &ability.source,
        controller: ability.controller,
        program: program
            .unwrap_or_else(|| super::selected_resolution_program(definition, ability, choices)),
        ability: Some(definition),
    };
    crate::game::spell_change::create(engine.rules_query(), effect_ids, &origin, requested)
}

/// Adds the zone batches of the effects to the batches that are staged before
/// the other mutations. A random order of cards that a batch moves was made
/// from the cards as they are now, so it is recorded before that batch. A
/// reveal of such a card names the object that the batch retires, so it is
/// staged before the batch too (rule 608.2c). Any other record keeps its
/// place, after the batches. The work is linear in the mutations, the
/// requests, the candidates of the records and the grants.
fn stage_before_requests(
    before_requests: Vec<Vec<ZoneChangeRequest>>,
    mutations: &mut Vec<MagicEventKind>,
    source_plan: &mut crate::game::payment::ManaSourcePaymentPlan,
) {
    if before_requests.is_empty() {
        return;
    }
    let moved: std::collections::BTreeSet<ObjectId> = before_requests
        .iter()
        .flatten()
        .map(|request| request.object)
        .collect();
    let (orders, rest) = std::mem::take(mutations)
        .into_iter()
        .partition::<Vec<_>, _>(|mutation| {
            matches!(
                mutation,
                MagicEventKind::RegionRandomSelection(record)
                    if record.candidates.iter().any(|card| moved.contains(card))
            ) || matches!(
                mutation,
                MagicEventKind::ObjectKnowledgeGranted { grants, .. }
                    if grants.iter().any(|grant| moved.contains(&grant.object))
            ) || matches!(
                mutation,
                // A manifested card must already be face down as it enters.
                MagicEventKind::FaceStateChanged { object, after, .. }
                    if after.face_down == Some(super::super::manifest::MANIFEST_FACE_DOWN)
                        && moved.contains(object)
            )
        });
    *mutations = rest;
    source_plan.mutations.extend(orders);
    source_plan.zone_change_batches.extend(before_requests);
}
