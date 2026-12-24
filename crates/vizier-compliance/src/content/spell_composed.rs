use vizier_content_magic::{
    AbilityAst, CardCastingRestriction, CounterKind, EffectDuration, EffectRecipient, EffectSpec,
    KeywordConstraint, NumberExpr, NumberVariable, PermanentType, SpellEffectSpec, TargetSpec,
    TargetSpecPredicate, VariableDefinition,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{granted_keyword_operand, permanent_type_operand, permanent_type_operands};
use crate::ComplianceError;
use crate::content_support::{
    boolean_operand, composed_spell, number_expr_operand, positive_i64_operand, rule_key_operand,
};

pub(super) fn attacking_mass_damage(amount: &proto::Value) -> Result<AbilityAst, ComplianceError> {
    Ok(untargeted(vec![EffectSpec::Primitive(
        vizier_content_magic::EffectPrimitive::MassDamage {
            opponents_only: false,
            exclude_source: false,
            amount: number_expr_operand(amount)?,
            permanent_types: vec![PermanentType::Creature],
            required_subtypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            keyword: None,
            attacking: true,
            players: false,
        },
    )]))
}

pub(super) fn mass_damage(operands: &[proto::Value]) -> Result<AbilityAst, ComplianceError> {
    let (amount, permanent_type, keyword, players) = match operands {
        [amount, permanent_type, mode, players] if rule_key_operand(mode) == Some("all") => {
            (amount, permanent_type, None, players)
        }
        [amount, permanent_type, mode, keyword, players] => {
            let keyword = granted_keyword_operand(keyword)?;
            let keyword = match rule_key_operand(mode) {
                Some("required_keyword") => KeywordConstraint::Required(keyword),
                Some("excluded_keyword") => KeywordConstraint::Excluded(keyword),
                _ => {
                    return Err(ComplianceError::invalid(
                        "local mass damage requires a typed keyword constraint",
                    ));
                }
            };
            (amount, permanent_type, Some(keyword), players)
        }
        _ => {
            return Err(ComplianceError::invalid(
                "local mass damage requires amount, recipient, filter, and player scope",
            ));
        }
    };
    Ok(untargeted(vec![EffectSpec::Primitive(
        vizier_content_magic::EffectPrimitive::MassDamage {
            opponents_only: false,
            exclude_source: false,
            amount: number_expr_operand(amount)?,
            permanent_types: vec![permanent_type_operand(permanent_type)?],
            required_subtypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            keyword,
            attacking: false,
            players: boolean_operand(players)?,
        },
    )]))
}

pub(super) fn draw(
    count: &proto::Value,
    targeted_player: bool,
) -> Result<AbilityAst, ComplianceError> {
    let effects = vec![EffectSpec::Primitive(
        vizier_content_magic::EffectPrimitive::Draw {
            count: number_expr_operand(count)?,
            recipient: if targeted_player {
                EffectRecipient::Target
            } else {
                EffectRecipient::AbilityController
            },
        },
    )];
    Ok(if targeted_player {
        targeted(TargetSpecPredicate::Player, effects)
    } else {
        untargeted(effects)
    })
}

pub(super) fn damage(operands: &[proto::Value]) -> Result<AbilityAst, ComplianceError> {
    let (target, amount, controller_amount) = match operands {
        [target, amount] => (target, amount, None),
        [target, amount, controller, controller_amount]
            if rule_key_operand(controller) == Some("source_controller") =>
        {
            (target, amount, Some(controller_amount))
        }
        _ => {
            return Err(ComplianceError::invalid(
                "local damage requires target amount and optional source_controller amount",
            ));
        }
    };
    let predicate = match rule_key_operand(target) {
        Some("target") => TargetSpecPredicate::Any,
        Some("target_creature_or_planeswalker") => TargetSpecPredicate::CreatureOrPlaneswalker,
        Some("target_player_or_planeswalker") => TargetSpecPredicate::PlayerOrPlaneswalker,
        _ => {
            return Err(ComplianceError::invalid(
                "local damage requires target amount and optional source_controller amount",
            ));
        }
    };
    let mut effects = vec![EffectSpec::Primitive(
        vizier_content_magic::EffectPrimitive::DealDamage {
            kind: (),
            amount: vizier_content_magic::NumberExpr::Constant(positive_i64_operand(
                amount,
                "local damage amount",
            )?),
            recipient: EffectRecipient::Target,
        },
    )];
    if let Some(controller_amount) = controller_amount {
        effects.push(EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::DealDamage {
                kind: (),
                amount: vizier_content_magic::NumberExpr::Constant(positive_i64_operand(
                    controller_amount,
                    "local source-controller damage amount",
                )?),
                recipient: EffectRecipient::AbilityController,
            },
        ));
    }
    Ok(targeted(predicate, effects))
}

/// Reuse the primary effect's typed owner, appending a single controller draw.
pub(super) fn cantrip(operands: &[proto::Value]) -> Result<AbilityAst, ComplianceError> {
    let Some((primary, operands)) = operands.split_first() else {
        return Err(ComplianceError::invalid(
            "cantrip requires a primary effect",
        ));
    };
    let primary = match rule_key_operand(primary) {
        Some("pump_until_end_of_turn") => pump(operands)?,
        Some("deal_damage") => damage(operands)?,
        _ => {
            return Err(ComplianceError::invalid(
                "unsupported cantrip primary effect",
            ));
        }
    };
    let AbilityAst::SpellEffects(mut spell) = primary else {
        return Err(ComplianceError::invalid("cantrip primary must be a spell"));
    };
    spell.effects.push(EffectSpec::Primitive(
        vizier_content_magic::EffectPrimitive::Draw {
            count: NumberExpr::Constant(1),
            recipient: EffectRecipient::AbilityController,
        },
    ));
    Ok(AbilityAst::SpellEffects(spell))
}

pub(super) fn distribute_chosen_x_counters() -> AbilityAst {
    let mut ability = composed_spell(
        vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 0,
            maximum: vizier_content_magic::MAXIMUM_BOUNDED_ITEMS,
            predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }],
        vec![EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::DistributeCounters {
                counter: CounterKind::PlusOnePlusOne,
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
            },
        )],
        None,
    );
    if let AbilityAst::SpellEffects(spell) = &mut ability {
        spell.variable_definition =
            Some(VariableDefinition::OpponentGraveyardArtifactOrCreatureCards);
    }
    ability
}

pub(super) fn pump(operands: &[proto::Value]) -> Result<AbilityAst, ComplianceError> {
    let (power, toughness, qualifier) = match operands {
        [power, toughness] => (power, toughness, None),
        [power, toughness, target] => {
            let Some(proto::value::Kind::RuleKey(target)) = target.kind.as_ref() else {
                return Err(ComplianceError::invalid(
                    "local pump target must be a rule key",
                ));
            };
            if !matches!(
                target.as_str(),
                "blocking_creature"
                    | "trample"
                    | "each_attacking_creature"
                    | "each_blocking_creature"
                    | "each_controlled_creature"
            ) {
                return Err(ComplianceError::unsupported(
                    "local pump target is outside the portable vocabulary",
                ));
            }
            (power, toughness, Some(target.as_str()))
        }
        _ => {
            return Err(ComplianceError::invalid(
                "local pump operation requires power and toughness",
            ));
        }
    };
    let power = number_expr_operand(power)?;
    let toughness = number_expr_operand(toughness)?;
    match qualifier {
        None | Some("trample") => Ok(targeted_with(
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            [EffectSpec::Pump {
                power,
                toughness,
                recipient: EffectRecipient::Target,
            }]
            .into_iter()
            .chain(
                (qualifier == Some("trample")).then_some(EffectSpec::GrantKeyword {
                    keyword: vizier_content_magic::GrantedKeyword::Trample,
                    recipient: EffectRecipient::Target,
                }),
            )
            .collect(),
            Some(EffectDuration::UntilEndOfTurn),
            None,
        )),
        Some("blocking_creature") => Ok(targeted_with(
            TargetSpecPredicate::BlockingCreature,
            vec![EffectSpec::Pump {
                power,
                toughness,
                recipient: EffectRecipient::Target,
            }],
            Some(EffectDuration::UntilEndOfTurn),
            None,
        )),
        Some(role) => Ok(untargeted_with_duration(
            vec![EffectSpec::Primitive(
                vizier_content_magic::EffectPrimitive::ModifyCharacteristicsOfSet {
                    changes: vizier_content_magic::CharacteristicValues {
                        values: [power, toughness],
                        keys: std::marker::PhantomData,
                    },
                    selection: vizier_content_magic::MagicCharacteristicSetSelection {
                        color: None,
                        attacking: role == "each_attacking_creature",
                        blocking: role == "each_blocking_creature",
                        exclude_source: false,
                        relation: vizier_content_magic::MagicCharacteristicSetRelation::Any,
                        selector: (role == "each_controlled_creature").then(|| {
                            vizier_content_magic::ObjectSetSelector {
                                color: None,
                                color_negated: false,
                                region: vizier_content_magic::RegionKind::Battlefield,
                                region_owner: None,
                                permanent_types: vec![PermanentType::Creature],
                                controller: Some(EffectRecipient::AbilityController),
                                owner: None,
                                required_subtypes: Vec::new(),
                                excluded_subtypes: Vec::new(),
                                excluded_keywords: Vec::new(),
                                nontoken: false,
                                tapped: None,
                                tap_history: vizier_content_magic::ObjectSetTapHistory::Any,
                                original_expansion: None,
                                exclude_source: false,
                            }
                        }),
                    },
                    scale_by_count: false,
                    rider: None,
                },
            )],
            EffectDuration::UntilEndOfTurn,
        )),
    }
}

pub(super) fn target_player(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key != "tap_all_lands_and_empty_mana" {
        return Ok(None);
    }
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local mass land-tap operation requires target player",
        ));
    }
    Ok(Some(targeted(
        TargetSpecPredicate::Player,
        vec![
            EffectSpec::TapLandsControlledByTargetPlayer {
                mana_ability_only: false,
            },
            EffectSpec::EmptyTargetPlayerManaPool,
        ],
    )))
}

pub(super) fn tap_state(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key != "tap_or_untap" {
        return Ok(None);
    }
    if operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local tap-state operation requires one or more permanent types",
        ));
    }
    Ok(Some(targeted(
        TargetSpecPredicate::PermanentTypes(permanent_type_operands(&operation.operands)?),
        vec![EffectSpec::ChooseTappedState {
            recipient: EffectRecipient::Target,
        }],
    )))
}

pub(super) fn targeted(predicate: TargetSpecPredicate, effects: Vec<EffectSpec>) -> AbilityAst {
    targeted_with(predicate, effects, None, None)
}

pub(super) fn targeted_with(
    predicate: TargetSpecPredicate,
    effects: Vec<EffectSpec>,
    duration: Option<EffectDuration>,
    casting_restriction: Option<CardCastingRestriction>,
) -> AbilityAst {
    AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate,
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }],
        target_count_cost_increase: None,
        mode_choice: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        effects,
        duration,
        casting_restriction,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    })
}

pub(super) fn untargeted(effects: Vec<EffectSpec>) -> AbilityAst {
    untargeted_with_duration(effects, None)
}

fn untargeted_with_duration(
    effects: Vec<EffectSpec>,
    duration: impl Into<Option<EffectDuration>>,
) -> AbilityAst {
    AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: Vec::new(),
        target_count_cost_increase: None,
        mode_choice: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        effects,
        duration: duration.into(),
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn controller_draw_fixtures_match_oracle_programs() {
        let ruleset = vizier_content_magic::default_ruleset().unwrap();
        let grammar = vizier_content_magic::OracleGrammarCompiler::shared().unwrap();
        for (typed, oracle) in [
            ("controller_draw 1", "Draw a card."),
            (
                "cantrip pump_until_end_of_turn 1 1",
                "Target creature gets +1/+1 until end of turn.\nDraw a card.",
            ),
            (
                "cantrip deal_damage target 1",
                "Generic Draw deals 1 damage to any target.\nDraw a card.",
            ),
        ] {
            let source = format!(
                r#"compliance = 3;
id = "foundation.effects.local_draw_contract";
case = "Typed controller draw contract";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:5"];
covers = ["121.1"];
definitions {{
  card @subject {{ name = "Generic Draw"; types = [instant]; abilities {{ spell {typed}; }} }}
}}
state {{}}
actions {{}}
"#
            );
            let input = crate::parse_input(&source, "draw-contract.mtg").unwrap();
            let local = super::super::local_card_input(&input.definitions[0])
                .unwrap()
                .compile(&ruleset)
                .unwrap();
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000171", "name": "Generic Draw",
                "layout": "normal", "mana_cost": "", "type_line": "Instant", "oracle_text": oracle,
            });
            let oracle = grammar
                .compile_json_line(&source.to_string(), &ruleset)
                .unwrap();
            assert_eq!(local.abilities.len(), 1);
            // Node lowering records only the frame in the spec; the program
            // carries the behavior.
            assert_eq!(
                local.abilities[0].spec.kind, oracle.abilities[0].spec.kind,
                "{typed}"
            );
            assert_eq!(
                local.abilities[0].spec.targets, oracle.abilities[0].spec.targets,
                "{typed}"
            );
            assert_eq!(
                local.abilities[0].program, oracle.abilities[0].program,
                "{typed}"
            );
            assert_eq!(
                local.abilities[0].continuous_programs, oracle.abilities[0].continuous_programs,
                "{typed}"
            );
        }
        crate::draw_template_tests::generated_cases_agree_through_both_recipients();
    }
}
