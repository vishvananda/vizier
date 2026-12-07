//! Recognition only: the runtime must still implement every operation in order.
use super::{single_operation, unannounced, without_presentation};
use oracle_ir_grammar::model::ir;

#[derive(Debug, Clone)]
pub(super) struct GiftPhaseProtection {
    pub token: ir::TokenDefinition,
    pub count: i64,
}

pub(super) fn classify(ability: &ir::Ability) -> Option<GiftPhaseProtection> {
    let ir::Ability::Gift {
        gift,
        promised: Some(promised),
        unpromised: Some(unpromised),
    } = without_presentation(ability)
    else {
        return None;
    };
    let [delivery] = gift.as_slice() else {
        return None;
    };
    if !matches!(
        single_operation(delivery)?,
        ir::Operation::Keyword {
            actor: ir::PlayerSet::One(ir::PlayerRef::GiftedPlayer),
            action: ir::KeywordAction::TakeExtraTurn { times: None },
        }
    ) {
        return None;
    }
    let ir::Ability::Spell {
        announcement: paid_announcement,
        body: paid,
    } = without_presentation(promised)
    else {
        return None;
    };
    let ir::Ability::Spell {
        announcement: free_announcement,
        body: free,
    } = without_presentation(unpromised)
    else {
        return None;
    };
    if !unannounced(paid_announcement) || !unannounced(free_announcement) {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation: paid_token,
            ..
        },
        ir::Instruction::Effect {
            operation: phase, ..
        },
        ir::Instruction::Effect {
            operation: protect, ..
        },
        ir::Instruction::Effect {
            operation: paid_exile,
            ..
        },
    ] = paid.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation: free_token,
            ..
        },
        ir::Instruction::Effect {
            operation: free_exile,
            ..
        },
    ] = free.instructions.as_slice()
    else {
        return None;
    };
    let (token, count) = token_batch(paid_token)?;
    let (other, other_count) = token_batch(free_token)?;
    if serde_json::to_vec(&token).ok()? != serde_json::to_vec(&other).ok()?
        || count != other_count
        || !phase_controlled(phase)
        || !protect_controller(protect)
        || !exile_source(paid_exile)
        || !exile_source(free_exile)
    {
        return None;
    }
    Some(GiftPhaseProtection { token, count })
}

/// Preserve the individual typed effects before any ordered-program lowering.
/// This is deliberately not registered for card admission yet.
pub(super) fn authored(ability: &ir::Ability) -> Option<crate::AbilityAst> {
    use crate::{
        EffectCondition, EffectDuration, EffectPlayer, EffectPrimitive, EffectRecipient,
        EffectSpec, PhasingReturn, PhasingSubject, SourceMovement, ZoneMoveDestination,
        ZoneMovePlacement,
    };
    use vizier_content_text::effect::SourceMovementObject;
    use vizier_rules::{CapturedRuleKind, DurationPlayer, RegionKind};

    let plan = classify(ability)?;
    let token = super::tokens::creature(&plan.token, None)?;
    let conditional = |effect| EffectSpec::Conditional {
        condition: EffectCondition::GiftWasPromised,
        effect: Box::new(effect),
        otherwise: None,
    };
    let duration = EffectDuration::UntilNextTurn {
        player: DurationPlayer::EffectController,
    };
    Some(crate::ability_spec::spell_effects(
        Vec::new(),
        vec![
            EffectSpec::CreateToken {
                count: crate::ResolutionNumberExpressionSpec::Constant(plan.count),
                token,
            },
            conditional(EffectSpec::Phasing {
                recipient: PhasingSubject::ControlledPermanents(EffectPlayer::AbilityController),
                return_condition: PhasingReturn::NextUntap,
            }),
            conditional(EffectSpec::CreateRuleEffect {
                rule: CapturedRuleKind::PlayerLifeTotalLocked,
                recipient: EffectRecipient::AbilityController,
                duration: duration.clone(),
            }),
            conditional(EffectSpec::CreateRuleEffect {
                rule: CapturedRuleKind::PlayerProtectionFromEverything,
                recipient: EffectRecipient::AbilityController,
                duration,
            }),
            EffectSpec::Primitive(EffectPrimitive::MoveSource(SourceMovement {
                object: SourceMovementObject::Source,
                optional: false,
                destination: ZoneMoveDestination::SharedRegion {
                    region: RegionKind::Exile,
                    placement: ZoneMovePlacement::Top,
                },
                followup: None,
            })),
        ],
        None,
    ))
}

fn token_batch(operation: &ir::Operation) -> Option<(ir::TokenDefinition, i64)> {
    let (ir::PlayerSet::One(ir::PlayerRef::AbilityController), batch, false) =
        super::tokens::batch(operation)?
    else {
        return None;
    };
    let ir::TokenSpec {
        amount: ir::Expr::Constant(count),
        words: ir::TokenWords::CreatingEffect,
        recipe: ir::TokenRecipe::Defined(definition),
    } = batch
    else {
        return None;
    };
    (*count > 0).then_some((definition.clone(), *count))
}

fn phase_controlled(operation: &ir::Operation) -> bool {
    matches!(
        operation,
        ir::Operation::KeywordEach {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            },
            action: ir::ObjectKeywordAction::PhaseOut { until: None },
        }
    )
}

fn protect_controller(operation: &ir::Operation) -> bool {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        changes,
        duration: ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController),
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
    else {
        return false;
    };
    matches!(changes.as_slice(), [ir::Change::PlayerRule(ir::PlayerRule::LifeTotalLocked),
        ir::Change::PlayerRule(ir::PlayerRule::GrantKeyword(ir::PlayerKeyword::Protection(protection)))]
        if matches!(protection.as_ref(), ir::Protection::Objects { kind: ir::ObjectKind::Any, filter: ir::ObjectFilter::Any }))
}

fn exile_source(operation: &ir::Operation) -> bool {
    let ir::Operation::Move {
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return false;
    };
    qualifiers.is_empty() && arrival.counters.is_empty() && arrival.states.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_printed_gift_and_both_resolution_paths_are_required() {
        let values: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("testdata/perch-v240.json")).unwrap();
        let exact = values[0].clone();
        let parse = |value| serde_json::from_value::<ir::Ability>(value).unwrap();
        let got = classify(&parse(exact.clone())).expect("Perch v240");
        let crate::AbilityAst::SpellEffects(spell) =
            authored(&parse(exact.clone())).expect("typed ordered effects")
        else {
            panic!("spell effects");
        };
        let program = crate::compiler_gift::ordered_phase_program(&spell.effects)
            .expect("typed ordered program");
        assert_eq!(
            vizier_content_magic::ordered_gift_phase_program::token_count(&program),
            Some(4)
        );
        crate::default_ruleset()
            .unwrap()
            .verify(&program)
            .expect("verified program");
        assert_eq!(got.count, 4);
        assert!(matches!(
            got.token.power_toughness,
            Some((ir::Expr::Constant(2), ir::Expr::Constant(2)))
        ));
        assert!(matches!(
            got.token.subtypes.as_slice(),
            [oracle_ir_grammar::model::mtg_types::SubType::Bird]
        ));
        assert!(matches!(got.token.colors.as_slice(), [ir::ManaColor::Blue]));
        assert!(matches!(
            got.token.abilities.as_slice(),
            [ir::Ability::Keyword(ir::Keyword::Flying)]
        ));
        let mut bad = exact.clone();
        bad["args"]["ability"]["args"]["promised"]["args"]["body"]["instructions"][1]["args"]["operation"]
            ["args"]["actor"]["args"]["kind"] = "GiftedPlayer".into();
        assert!(classify(&parse(bad)).is_none());
        let mut bad = exact;
        bad["args"]["ability"]["args"]["unpromised"]["args"]["body"]["instructions"][0]["args"]["operation"]
            ["args"]["tokens"][0]["amount"]["args"] = 3.into();
        assert!(classify(&parse(bad)).is_none());
    }
}
