//! Ascend grants a persistent player designation before trigger observation.
use super::EngineFault;
use crate::CardPack;
use crate::state::{
    CITYS_BLESSING_DESIGNATION, CharacteristicQuery, CharacteristicRules, DesignationState,
    Duration, MagicEventKind, MagicState, ObjectRole, RuleTag, RulesSource, TypedValue,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::PlayerId;

pub(super) const RULE: RuleTag = RuleTag(702_131);

fn permanent_counts(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    checked: bool,
) -> Result<(BTreeMap<PlayerId, usize>, BTreeSet<PlayerId>), EngineFault> {
    let ascend = pack.ascend_keyword;
    let mut query = CharacteristicQuery::cached(state, pack.catalog(), rules, checked);
    let mut counts = BTreeMap::new();
    let mut ascenders = BTreeSet::new();
    for object in super::query::active_permanents(state, checked) {
        let current = query
            .derive_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        let Some(controller) = current.controller else {
            continue;
        };
        *counts.entry(controller).or_insert(0) += 1;
        if ascend.is_some_and(|keyword| current.keywords.contains(&keyword)) {
            ascenders.insert(controller);
        }
    }
    Ok((counts, ascenders))
}

fn grant(state: &MagicState, player: PlayerId) -> Option<MagicEventKind> {
    if crate::state::citys_blessing::has_blessing(state, state.active_game_id(), player) {
        return None;
    }
    let before = state
        .active_instance()
        .players
        .get(&player)?
        .designations
        .clone();
    let mut after = before.clone();
    after.push(DesignationState {
        id: state.free_designation(&before),
        kind: CITYS_BLESSING_DESIGNATION,
        slot: 0,
        value: TypedValue::Bool(true),
        source: RulesSource::Rule(RULE),
        created_at: state.next_timestamp,
        duration: Duration::Permanent,
    });
    Some(MagicEventKind::PlayerDesignationsChanged {
        game: state.active_game_id(),
        player,
        before,
        after,
    })
}

pub(super) fn permanent_mutations(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    checked: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if pack.ascend_keyword.is_none()
        || (!checked && state.has_stable_battlefield(state.active_game_id(), pack.catalog(), rules))
    {
        return Ok(Vec::new());
    }
    let (counts, ascenders) = permanent_counts(state, pack, rules, checked)?;
    Ok(ascenders
        .into_iter()
        .filter(|player| counts.get(player).copied().unwrap_or(0) >= 10)
        .filter_map(|player| grant(state, player))
        .collect())
}

pub(super) fn spell_mutation(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    player: PlayerId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let (counts, _) = permanent_counts(state, pack, rules, false)?;
    Ok(if counts.get(&player).copied().unwrap_or(0) >= 10 {
        grant(state, player)
    } else {
        None
    })
}

pub(super) fn plan(
    engine: &super::MagicEngine,
    player: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    mutations.extend(spell_mutation(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        player,
    )?);
    Ok(())
}

pub(super) fn evaluate_action(
    inputs: &[vizier_rules::Register],
    registers: &crate::state::EvaluationRegisterFile,
    effects: &mut Vec<super::evaluator::ProgramEffect>,
) -> Result<(), super::evaluator::EvaluationError> {
    let [player] = inputs else {
        return Err(super::evaluator::EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::Ascend,
        ));
    };
    effects.push(super::evaluator::ProgramEffect::CoreAction(
        super::evaluator::CoreActionEffect::Ascend {
            player: super::evaluator::player_value(registers, player.index)?,
        },
    ));
    Ok(())
}

#[cfg(test)]
#[path = "ascend_tests.rs"]
pub(crate) mod tests;

/// Whether the resolving spell has ascend, so that its controller can get the
/// blessing as it starts to resolve (rule 702.131a). A pack without ascend
/// derives nothing.
pub(super) fn spell_ascends(engine: &super::MagicEngine, object: vizier_core::ObjectId) -> bool {
    engine.pack.ascend_keyword.is_some_and(|keyword| {
        engine
            .rules_query()
            .current_characteristics(object)
            .is_ok_and(|current| current.keywords.contains(&keyword))
    })
}

/// Ascend's spell form is evaluated once when an instant or sorcery actually
/// begins resolving. Illegal-target and countered spells never reach this event.
pub(super) fn after_event(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    event: &MagicEventKind,
    checked: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut mutations = permanent_mutations(state, pack, rules, checked)?;
    let MagicEventKind::StackResolvingChanged {
        game,
        flow,
        before: None,
        after: Some(object),
        // A restored start is no new resolution.
        observed_start: None,
        ..
    } = event
    else {
        return Ok(mutations);
    };
    let Some(value) = state.objects().get(*object) else {
        return Ok(mutations);
    };
    let ObjectRole::Spell(spell) = &value.role else {
        return Ok(mutations);
    };
    let Some(keyword) = pack.ascend_keyword else {
        return Ok(mutations);
    };
    let current = CharacteristicQuery::cached(state, pack.catalog(), rules, checked)
        .derive_shared(*object)
        .map_err(|_| EngineFault::Characteristics)?;
    let instant = pack.instant_type();
    let sorcery = pack.catalog().registries.card_types.id_for("Sorcery");
    if !current.keywords.contains(&keyword)
        || ![instant, sorcery]
            .into_iter()
            .flatten()
            .any(|kind| current.type_line.card_types.contains(&kind))
    {
        return Ok(mutations);
    }
    let program = vizier_content_magic::ascend_program::spell();
    let report = pack
        .ruleset()
        .verify(&program)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let query = super::query::RulesQuery::for_flow(
        state,
        crate::state::FlowAddress {
            game: *game,
            flow: *flow,
        },
        pack,
        rules,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    let effects = super::evaluator::evaluate_verified(
        &query,
        pack.ruleset(),
        &program,
        report,
        vec![super::evaluator::RuntimeValue::Player(spell.controller)],
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    for effect in effects {
        let super::evaluator::ProgramEffect::CoreAction(
            super::evaluator::CoreActionEffect::Ascend { player },
        ) = effect
        else {
            return Err(EngineFault::ProgramEvaluation);
        };
        if !mutations.iter().any(|event| matches!(event, MagicEventKind::PlayerDesignationsChanged { player: pending, .. } if *pending == player)) {
            mutations.extend(spell_mutation(state, pack, rules, player)?);
        }
    }
    Ok(mutations)
}
