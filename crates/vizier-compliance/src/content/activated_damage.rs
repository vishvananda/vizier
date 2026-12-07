//! Typed local authoring of targeted and simultaneous set damage.
#[allow(
    clippy::wildcard_imports,
    reason = "private semantic shard shares the parent adapter’s typed imports"
)]
use super::*;

pub(super) fn activated_damage(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: vizier_content_magic::ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ast = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("deal_damage", [target, amount])
            if matches!(
                rule_key_operand(target),
                Some("target" | "target_player_or_planeswalker" | "target_opponent")
            ) =>
        {
            let predicate = match rule_key_operand(target) {
                Some("target") => TargetSpecPredicate::Any,
                Some("target_opponent") => TargetSpecPredicate::OpponentPlayer,
                _ => TargetSpecPredicate::PlayerOrPlaneswalker,
            };
            activated_effects(
                ordinary_activation(mana_cost, ability.taps_source),
                vec![one(predicate)],
                vec![EffectSpec::Primitive(EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Constant(positive_i64_operand(
                        amount,
                        "local activated damage amount",
                    )?),
                    recipient: EffectRecipient::Target,
                })],
                None,
            )
        }
        ("deal_damage", [target, amount, controller, controller_amount])
            if rule_key_operand(target) == Some("target")
                && rule_key_operand(controller) == Some("source_controller") =>
        {
            activated_effects(
                ordinary_activation(mana_cost, ability.taps_source),
                vec![one(TargetSpecPredicate::Any)],
                vec![
                    EffectSpec::Primitive(EffectPrimitive::DealDamage {
                        kind: (),
                        amount: NumberExpr::Constant(positive_i64_operand(
                            amount,
                            "local activated damage amount",
                        )?),
                        recipient: EffectRecipient::Target,
                    }),
                    EffectSpec::Primitive(EffectPrimitive::DealDamage {
                        kind: (),
                        amount: NumberExpr::Constant(positive_i64_operand(
                            controller_amount,
                            "local activated source-controller damage amount",
                        )?),
                        recipient: EffectRecipient::AbilityController,
                    }),
                ],
                None,
            )
        }
        ("draw_then_discard_chosen", [draw_count, discard_count]) => activated_effects(
            ordinary_activation(mana_cost, ability.taps_source),
            Vec::new(),
            vec![super::draw_discard::effect(draw_count, discard_count)?],
            None,
        ),
        ("deal_damage_to_target_and_opponent_chosen_target", [amount]) => activated_effects(
            ordinary_activation(mana_cost, ability.taps_source),
            vec![
                one(TargetSpecPredicate::Any),
                TargetSpec {
                    count_binding: vizier_content_magic::TargetCountBinding::Fixed,
                    minimum: 1,
                    maximum: 1,
                    predicate: TargetSpecPredicate::Any,
                    distinct: true,
                    chooser: vizier_content_magic::TargetChooser::OpponentChosenByAbilityController,
                },
            ],
            vec![EffectSpec::Primitive(EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(positive_i64_operand(
                    amount,
                    "local split-authority damage amount",
                )?),
                recipient: EffectRecipient::Target,
            })],
            None,
        ),
        ("deal_damage_each", [amount, permanent_type, all, players])
            if rule_key_operand(all) == Some("all") =>
        {
            let selector = MassDamageSelector {
                permanent_types: vec![permanent_type_operand(permanent_type)?],
                required_subtypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                keyword: None,
                attacking: false,
                players: boolean_operand(players)?,
            };
            activated_effects(
                ordinary_activation(mana_cost, ability.taps_source),
                Vec::new(),
                vec![EffectSpec::Primitive(
                    vizier_content_magic::EffectPrimitive::MassDamage {
                        opponents_only: false,
                        exclude_source: false,
                        amount: number_expr_operand(amount)?,
                        permanent_types: selector.permanent_types,
                        required_subtypes: selector.required_subtypes,
                        excluded_subtypes: selector.excluded_subtypes,
                        keyword: selector.keyword,
                        attacking: selector.attacking,
                        players: selector.players,
                    },
                )],
                None,
            )
        }
        ("deal_damage_each_opponent", [amount]) => activated_effects(
            ordinary_activation(mana_cost, ability.taps_source),
            Vec::new(),
            vec![EffectSpec::OpponentDamage {
                amount: NumberExpr::Constant(positive_i64_operand(
                    amount,
                    "local opponent damage amount",
                )?),
            }],
            None,
        ),
        ("deal_damage_each", [amount, permanent_type, keyword_mode, keyword, players]) => {
            let keyword = granted_keyword_operand(keyword)?;
            let keyword = match rule_key_operand(keyword_mode) {
                Some("required_keyword") => KeywordConstraint::Required(keyword),
                Some("excluded_keyword") => KeywordConstraint::Excluded(keyword),
                _ => {
                    return Err(ComplianceError::invalid(
                        "local mass damage requires a typed keyword constraint",
                    ));
                }
            };
            activated_effects(
                ordinary_activation(mana_cost, ability.taps_source),
                Vec::new(),
                vec![EffectSpec::Primitive(
                    vizier_content_magic::EffectPrimitive::MassDamage {
                        opponents_only: false,
                        exclude_source: false,
                        amount: number_expr_operand(amount)?,
                        permanent_types: vec![permanent_type_operand(permanent_type)?],
                        required_subtypes: Vec::new(),
                        excluded_subtypes: Vec::new(),
                        keyword: Some(keyword),
                        attacking: false,
                        players: boolean_operand(players)?,
                    },
                )],
                None,
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    }))
}
