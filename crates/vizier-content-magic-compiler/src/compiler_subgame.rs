use std::collections::BTreeSet;

#[cfg(test)]
use vizier_rules::IntegerDivisionRounding;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, Register, Ruleset, RulesetError, ValueType, VerificationError,
    VerificationErrorKind,
};

#[cfg(test)]
use crate::{AbilityAst, SubgameDeckSource, SubgameResultPlayers};
use crate::{AbilityKind, AbilitySpec, EffectSpec, ResolutionSubgameDefinition};

#[cfg(test)]
#[path = "compiler_subgame_tests.rs"]
mod tests;

pub(crate) fn definition(spec: &AbilitySpec) -> Option<ResolutionSubgameDefinition> {
    let [EffectSpec::PlaySubgame { definition, .. }] = spec.effects.as_slice() else {
        return None;
    };
    Some(*definition)
}

pub(crate) fn verify_stage(spec: &AbilitySpec, ruleset: &Ruleset) -> Result<(), RulesetError> {
    let nested_stage = spec
        .mode_choice
        .iter()
        .flat_map(|choice| &choice.modes)
        .flat_map(|mode| &mode.effects)
        .any(contains_stage)
        || spec
            .resolution_payment
            .iter()
            .flat_map(|payment| {
                payment
                    .preparation_effects
                    .iter()
                    .chain(&payment.alternate_effects)
            })
            .any(contains_stage);
    if !nested_stage && !spec.effects.iter().any(contains_stage) {
        return Ok(());
    }
    let invalid = || {
        RulesetError::Verification(VerificationError {
            kind: VerificationErrorKind::InvalidSemanticValue,
            detail:
                "subgame resolution requires a sole suspension and supported player-set aftermath"
                    .into(),
        })
    };
    let [EffectSpec::PlaySubgame { aftermath, .. }] = spec.effects.as_slice() else {
        return Err(invalid());
    };
    let EffectSpec::SelectedPlayersLoseLifeFraction { divisor, rounding } = aftermath.as_ref()
    else {
        return Err(invalid());
    };
    if nested_stage
        || spec.kind != AbilityKind::Spell
        || spec.activation.is_some()
        || spec.trigger.is_some()
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || spec.duration.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        || spec.resolution_object_choice.is_some()
        || !spec.resolution_objects.is_empty()
        || !spec.resolution_mana_spend_restrictions.is_empty()
        || crate::life_fraction_phrase(*divisor, *rounding).is_none()
    {
        return Err(invalid());
    }
    ruleset.require_capabilities(&BTreeSet::from([Capability::Subgames]))
}

fn contains_stage(effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::PlaySubgame { .. } | EffectSpec::SelectedPlayersLoseLifeFraction { .. } => true,
        EffectSpec::Conditional {
            effect, otherwise, ..
        } => contains_stage(effect) || otherwise.as_deref().is_some_and(contains_stage),
        EffectSpec::ScheduleEffect {
            effect: crate::ScheduledPayload::Resolve(effect),
            ..
        }
        | EffectSpec::CreateDelayedZoneChangeTrigger { effect, .. } => contains_stage(effect),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            followup: Some(crate::SourceMovementFollowup::Effects(effects)),
            ..
        })) => effects.iter().any(contains_stage),
        EffectSpec::BinaryBranch {
            success, failure, ..
        } => success.iter().chain(failure).any(contains_stage),
        _ => false,
    }
}

#[cfg(test)]
pub(crate) fn library_subgame_life_loss(
    result_players: SubgameResultPlayers,
    divisor: u16,
    rounding: IntegerDivisionRounding,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::PlaySubgame {
                definition: ResolutionSubgameDefinition {
                    decks: SubgameDeckSource::Libraries,
                    result_players,
                },
                aftermath: Box::new(EffectSpec::SelectedPlayersLoseLifeFraction {
                    divisor,
                    rounding,
                }),
            }],
            None,
        ),
        "subgame.library_decks_followed_by_life_loss",
        "subgame.play",
    )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::PlaySubgame { aftermath, .. }] = spec.effects.as_slice() else {
        return None;
    };
    let EffectSpec::SelectedPlayersLoseLifeFraction { divisor, rounding } = aftermath.as_ref()
    else {
        return None;
    };
    let players = Register::new(0, ValueType::PlayerSet);
    let player = Register::new(1, ValueType::Player);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![players],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ForEach {
                collection: players,
                item: player,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: crate::life_fraction::loss_operations(player, 2, *divisor, *rounding),
            },
            Operation::Return,
        ],
    })
}
