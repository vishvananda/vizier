// Expand random outcomes using the trigger resolution state and bounds.
fn expand_random_outcomes(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    effects: Vec<ProgramEffect>,
) -> Result<(Vec<MagicEventKind>, Vec<ProgramEffect>), EngineFault> {
    let mut rng = engine.state.rng;
    let mut mutations = Vec::new();
    let mut expanded = Vec::new();
    for effect in effects {
        if let ProgramEffect::RequireSourceAttackAtRandomOpponent { maximum_players } = effect {
            if let Some((next, random, requirement)) =
                sample_directed_attack(engine, ability, rng, maximum_players)?
            {
                rng = next;
                mutations.push(random);
                expanded.push(requirement);
            }
            continue;
        }
        if let ProgramEffect::PlaceRandomMissingCounter { recipient, kinds } = effect {
            if let Some((next, random, placement)) =
                sample_missing_counter(engine, &recipient, rng, kinds)?
            {
                rng = next;
                mutations.push(random);
                expanded.push(placement);
            }
            continue;
        }
        if let ProgramEffect::CoinFlipTargetSacrifice { target } = effect {
            let (heads, rng_after, event) = super::random_outcome::binary(engine, rng)?;
            rng = rng_after;
            mutations.push(event);
            if !heads {
                expanded.push(ProgramEffect::CoreAction(
                    CoreActionEffect::SacrificeObject { target },
                ));
            }
            continue;
        }
        if let ProgramEffect::RepeatCoinFlipDamage {
            controller,
            opponent,
        } = effect
        {
            expand_repeated_coin_flip_damage(
                engine,
                &mut rng,
                controller,
                &opponent,
                &mut mutations,
                &mut expanded,
            )?;
            continue;
        }
        if let ProgramEffect::SampleFixedCoinBatch {
            ability: primary,
            count,
        } = effect
        {
            let batch = fixed_coin_batch::resolve(engine, ability, primary, count, rng)?;
            rng = batch.rng;
            mutations.extend(batch.events);
            expanded.extend(batch.effects);
            continue;
        }
        let ProgramEffect::ResolveRandomBinaryOutcome {
            ability: primary,
            repeating_life_stakes: false,
        } = effect
        else {
            expanded.push(effect);
            continue;
        };
        if primary != ability.definition {
            return Err(EngineFault::AbilityDefinition);
        }
        let linked = engine
            .pack
            .catalog()
            .linked_ability_pair(primary)
            .and_then(|id| engine.pack.catalog().ability(id))
            .ok_or(EngineFault::AbilityDefinition)?;
        let program_id = linked
            .programs
            .resolution
            .ok_or(EngineFault::AbilityProgram)?;
        let (program, verification) = engine
            .pack
            .verified_program(program_id)
            .ok_or(EngineFault::AbilityProgram)?;
        let (outcome, rng_after, event) = super::random_outcome::binary(engine, rng)?;
        rng = rng_after;
        mutations.push(event);
        let mut linked_state = ability.clone();
        linked_state.definition = linked.id;
        linked_state.program = program_id;
        let parameters = stack_parameters(
            engine.rules_query(),
            program,
            linked,
            &linked_state,
            &StackChoices::default(),
            Some(outcome),
        )
        .ok_or(EngineFault::ProgramEvaluation)?;
        let mut branch = evaluate_stack_program(
            engine.rules_query(),
            &linked_state,
            linked,
            program,
            verification,
            parameters,
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?;
        super::text_words::program_effects(engine, &ability.source, &mut branch);
        if branch.iter().any(|effect| {
            matches!(
                effect,
                ProgramEffect::ResolveRandomBinaryOutcome { .. }
                    | ProgramEffect::SampleFixedCoinBatch { .. }
                    | ProgramEffect::SampleUncalledCoinsPerObject { .. }
                    | ProgramEffect::StartCalledCoinSeries { .. }
                    | ProgramEffect::PlaceRandomMissingCounter { .. }
            )
        }) {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        expanded.extend(branch);
    }
    Ok((mutations, expanded))
}

fn sample_directed_attack(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    rng: vizier_core::RngSnapshot,
    maximum_players: u16,
) -> Result<Option<(vizier_core::RngSnapshot, MagicEventKind, ProgramEffect)>, EngineFault> {
    if engine.active_game().player_ring.len() > usize::from(maximum_players) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let rules = engine.rules_query();
    let mut opponents = rules
        .participating_players_iter()
        .filter(|&player| rules.players_are_opponents(ability.controller, player));
    let domain = opponents.clone().count() as u64;
    if domain == 0 {
        return Ok(None);
    }
    let (index, next, event) =
        super::random_outcome::index(engine.state.active_game_id(), rng, domain)?;
    let index = usize::try_from(index).map_err(|_| EngineFault::ProgramEvaluation)?;
    let opponent = opponents.nth(index).ok_or(EngineFault::ProgramEvaluation)?;
    Ok(Some((
        next,
        event,
        ProgramEffect::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::AttackIfAble,
            subject: super::rule_query_effect::Subject::DirectedAttack(
                ability.source.clone(),
                opponent,
            ),
            duration: vizier_rules::DurationKind::UntilEndOfCombat,
        },
    )))
}

fn sample_missing_counter(
    engine: &MagicEngine,
    source: &crate::state::ObjectReference,
    rng: vizier_core::RngSnapshot,
    whitelist: vizier_rules::RandomMissingCounterKinds,
) -> Result<Option<(vizier_core::RngSnapshot, MagicEventKind, ProgramEffect)>, EngineFault> {
    use crate::state::{EvaluatedProposal, ObjectReference, ObjectRole, TargetRef};

    let ObjectReference::Live(object) = *source else {
        return Ok(None);
    };
    let Some(current) = engine.rules_query().object(object) else {
        return Ok(None);
    };
    if !matches!(&current.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
        return Ok(None);
    }
    let missing: smallvec::SmallVec<[vizier_rules::CounterKind; 10]> = whitelist
        .kinds()
        .filter(|&kind| !current.counters.contains_key(&super::source_counter::kind_id(kind)))
        .collect();
    if missing.is_empty() {
        return Ok(None);
    }
    let (index, next, event) =
        super::random_outcome::index(engine.state.active_game_id(), rng, missing.len() as u64)?;
    let index = usize::try_from(index).map_err(|_| EngineFault::ProgramEvaluation)?;
    let counter = missing.get(index).ok_or(EngineFault::ProgramEvaluation)?;
    Ok(Some((
        next,
        event,
        ProgramEffect::Proposal(EvaluatedProposal::CounterChange {
            target: TargetRef::Object(object),
            counter_kind: counter.runtime_tag(),
            amount: 1,
        }),
    )))
}

pub(super) fn expand_standalone_random_outcomes(
    engine: &MagicEngine,
    effects: Vec<ProgramEffect>,
) -> Result<(Vec<MagicEventKind>, Vec<ProgramEffect>), EngineFault> {
    let mut rng = engine.state.rng;
    let mut mutations = Vec::new();
    let mut expanded = Vec::new();
    for effect in effects {
        if let ProgramEffect::RepeatCoinFlipDamage {
            controller,
            opponent,
        } = effect
        {
            expand_repeated_coin_flip_damage(
                engine,
                &mut rng,
                controller,
                &opponent,
                &mut mutations,
                &mut expanded,
            )?;
        } else if matches!(
            effect,
            ProgramEffect::ResolveRandomBinaryOutcome {
                repeating_life_stakes: false,
                ..
            }
        ) {
            return Err(EngineFault::InvalidResolutionEffect);
        } else {
            expanded.push(effect);
        }
    }
    Ok((mutations, expanded))
}

fn expand_repeated_coin_flip_damage(
    engine: &MagicEngine,
    rng: &mut vizier_core::RngSnapshot,
    controller: PlayerId,
    opponent: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
    expanded: &mut Vec<ProgramEffect>,
) -> Result<(), EngineFault> {
    let &TargetRef::Player(opponent) = opponent else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    loop {
        let (controller_heads, rng_after, controller_event) =
            super::random_outcome::binary(engine, *rng)?;
        *rng = rng_after;
        mutations.push(controller_event);
        let (opponent_heads, rng_after, opponent_event) =
            super::random_outcome::binary(engine, *rng)?;
        *rng = rng_after;
        mutations.push(opponent_event);
        if !controller_heads {
            expanded.push(ProgramEffect::Damage {
                target: TargetRef::Player(controller),
                amount: 1,
            });
        }
        if !opponent_heads {
            expanded.push(ProgramEffect::Damage {
                target: TargetRef::Player(opponent),
                amount: 1,
            });
        }
        if controller_heads && opponent_heads {
            break;
        }
    }
    Ok(())
}
