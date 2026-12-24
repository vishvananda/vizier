use vizier_content_magic::EffectPrimitive;
#[path = "activated_damage.rs"]
mod damage;
use damage::activated_damage;
#[path = "activated_draw_discard.rs"]
mod draw_discard;
#[path = "activated_land_type_counter.rs"]
mod land_type_counter;
use super::{
    AbilityAst, ComplianceError, SetTappedRecipient, StructuredAbility, ability_ordinal,
    activated_banding_grant, activation_mana_cost, boolean_operand, color_operand,
    granted_keyword_operand, integer_operand, number_expr_operand, permanent_selector_operands,
    permanent_type_operand, permanent_type_operands, positive_i64_operand, positive_u32_operand,
    prevention, proto, rule_key_operand, target_subtype_operand, token,
};
use crate::content_support::{
    activation_source_disposition, composed_activation as ordinary_activation,
};
use vizier_content_magic::{
    AbilityZone, ActivationAuthority, ActivationSpec, ActivationTiming, ActivationTracking,
    AdditionalCostSpec, DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageReplacementAmount, DamageReplacementOutcome, DamageSourceSpec, DurationCharacteristic,
    DurationComparison, DurationCondition, DurationObject, DurationPlayer, EffectCondition,
    EffectDuration, EffectPlayer, EffectRecipient, EffectSpec, GrantedKeyword, KeywordConstraint,
    MassDamageSelector, NumberExpr, PermanentType, PreventedDamageKind, ScheduleBoundaryKind,
    TargetChooser, TargetSpec, TargetSpecPredicate,
};
#[path = "activated_characteristics.rs"]
mod characteristics;
#[path = "activated_condition.rs"]
mod condition;
#[path = "activated_control.rs"]
mod control;
#[path = "activated_cost.rs"]
mod cost;
#[path = "activated_cycling.rs"]
mod cycling;
#[path = "activated_legacy.rs"]
mod legacy;
#[path = "activated_ordered_zones.rs"]
mod ordered_zones;
#[path = "activated_schedule.rs"]
mod schedule;
#[path = "activated_typecycling.rs"]
mod typecycling;
#[path = "activated_unearth.rs"]
mod unearth;
type StructuredResult = Result<StructuredAbility, ComplianceError>;
fn activated_effects(
    activation: ActivationSpec,
    targets: Vec<TargetSpec>,
    effects: Vec<EffectSpec>,
    duration: Option<EffectDuration>,
) -> AbilityAst {
    AbilityAst::ActivatedEffects {
        activation,
        additional_costs: Vec::new(),
        targets,
        mode_choice: None,
        effects,
        duration,
    }
}
fn one(predicate: TargetSpecPredicate) -> TargetSpec {
    TargetSpec {
        count_binding: vizier_content_magic::TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate,
        distinct: true,
        chooser: vizier_content_magic::TargetChooser::AbilityController,
    }
}
pub(super) fn structured(index: usize, ability: &proto::AbilityDefinition) -> StructuredResult {
    let normalized = legacy::normalize(ability)?;
    let ability = normalized.as_ref();
    let mut structured = structured_without_conditions(index, ability)?;
    let AbilityAst::ActivatedEffects { activation, .. } = &mut structured.ast else {
        return Err(ComplianceError::invalid(
            "local activated ability did not produce an activated effect",
        ));
    };
    let disposition = activation_source_disposition(ability)?;
    if disposition != vizier_content_magic::ActivationSourceDisposition::None {
        activation.source_disposition = disposition;
    }
    activation.conditions = condition::from_proto(ability)?;
    if ability.once_each_turn {
        if activation.tracking != vizier_content_magic::ActivationTracking::None {
            return Err(ComplianceError::invalid(
                "once_each_turn cannot combine with an operation that tracks its own activations",
            ));
        }
        activation.tracking = vizier_content_magic::ActivationTracking::OnceEachTurn;
    }
    schedule::apply(ability, &mut structured.ast)?;
    Ok(structured)
}
fn structured_without_conditions(
    index: usize,
    ability: &proto::AbilityDefinition,
) -> StructuredResult {
    let [operation] = ability.operations.as_slice() else {
        return Err(ComplianceError::invalid(
            "local activated ability requires one operation",
        ));
    };
    if let Some(scavenging) = super::scavenging::activated(index, ability, operation)? {
        return Ok(scavenging);
    }
    let mana_cost = ability
        .activation_mana_cost
        .as_ref()
        .ok_or_else(|| ComplianceError::invalid("local activated ability requires mana cost"))?;
    let mana_cost = activation_mana_cost(mana_cost)?;
    if operation.operation_key == "turn_source_face_up" {
        if !operation.operands.is_empty() || ability.taps_source {
            return Err(ComplianceError::invalid(
                "turn-face-up action has no operands or tap cost",
            ));
        }
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: activated_effects(
                ordinary_activation(mana_cost, false),
                Vec::new(),
                vec![EffectSpec::turn_source_face_up()],
                None,
            ),
        });
    }
    if operation.operation_key == "cycling" {
        return cycling::structured(index, ability, mana_cost, operation);
    }
    if operation.operation_key == "typecycling" {
        return typecycling::structured(index, ability, mana_cost, operation);
    }
    if operation.operation_key == "unearth" {
        return unearth::structured(index, ability, mana_cost, operation);
    }
    let attached_zero_cost =
        operation.operation_key == "set_tapped" && is_attached_untap(&operation.operands);
    let intrinsic_zero_cost = matches!(
        operation.operation_key.as_str(),
        "redirect_next_damage_from_source_to_owner"
            | "self_pump_and_keyword_choice_until_end_of_turn"
    );
    let has_crew_cost = operation.operation_key == "change_characteristics"
        && ability
            .costs
            .iter()
            .any(|cost| cost.kind == "tap_creatures_total_power");
    let source_disposition = activation_source_disposition(ability)?;
    if mana_cost.symbols.is_empty()
        && !ability.taps_source
        && !source_disposition.leaves_battlefield()
        && !attached_zero_cost
        && !intrinsic_zero_cost
        && !has_crew_cost
    {
        return Err(ComplianceError::invalid(
            "local activated ability requires a mana or tap cost",
        ));
    }
    if ability.taps_source && !cost::supports_tap_cost(&operation.operation_key) {
        return Err(ComplianceError::unsupported(
            "this local activated operation does not support a tap cost",
        ));
    }
    if operation.operation_key == "move_owned_region_then_shuffle" {
        return ordered_zones::structured(index, ability, mana_cost, operation);
    }
    if operation.operation_key == "mill_target_player" {
        return ordered_zones::mill_target_player(index, ability, mana_cost, operation);
    }
    if !matches!(
        operation.operation_key.as_str(),
        "draw_cards" | "target_pump_until_end_of_turn" | "target_pump_while_source_tapped"
    ) && !ability.costs.is_empty()
        && !has_crew_cost
    {
        return Err(ComplianceError::unsupported(
            "this local activated operation does not support an additional cost",
        ));
    }
    if let Some(gaea) = super::gaea::activated(index, ability, mana_cost.clone(), operation)? {
        return Ok(gaea);
    }
    if operation.operation_key == "create_token" {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: token::activated(mana_cost, ability.taps_source, &operation.operands)?,
        });
    }
    if operation.operation_key == "prevent_damage" {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: prevention::activated(mana_cost, ability.taps_source, &operation.operands)?,
        });
    }
    if is_chosen_source_prevention(&operation.operation_key) {
        return chosen_source_prevention(index, ability, mana_cost, operation);
    }
    if let Some(redirection) = damage_redirection(index, ability, &mana_cost, operation)? {
        return Ok(redirection);
    }
    if operation.operation_key == "put_counter_set_basic_land_type" {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: land_type_counter::land_type_counter(
                mana_cost,
                ability.taps_source,
                &operation.operands,
            )?,
        });
    }
    if operation.operation_key == "chosen_discard" {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: chosen_discard(mana_cost, ability.taps_source, &operation.operands)?,
        });
    }
    if let Some(ability) = activated_damage(index, ability, mana_cost.clone(), operation)? {
        return Ok(ability);
    }
    if let Some(ability) = activated_destruction(index, ability, mana_cost.clone(), operation)? {
        return Ok(ability);
    }
    if matches!(
        operation.operation_key.as_str(),
        "put_source_counters_up_to_x" | "put_source_counters"
    ) {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: super::clockwork::activated(mana_cost, ability, operation)?,
        });
    }
    let ast = general_activated_ast(mana_cost, ability, operation)?;
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    })
}
fn general_activated_ast(
    mana_cost: vizier_content_magic::ManaCostExpr,
    ability: &proto::AbilityDefinition,
    operation: &proto::TypedOperation,
) -> Result<AbilityAst, ComplianceError> {
    Ok(
        match (
            operation.operation_key.as_str(),
            operation.operands.as_slice(),
        ) {
            ("equip", []) if !ability.taps_source => {
                let mut activation = ordinary_activation(mana_cost, false);
                activation.timing = ActivationTiming::Sorcery;
                activation.equip = true;
                activated_effects(
                    activation,
                    vec![vizier_content_magic::equip_target_spec()],
                    vec![EffectSpec::AttachSourceToTarget { optional: false }],
                    None,
                )
            }
            ("cant_be_blocked_until_end_of_turn", operands) => {
                unblockable(mana_cost, ability.taps_source, operands)?
            }
            ("cant_be_regenerated_until_end_of_turn", operands) => {
                regeneration_prohibition(mana_cost, ability.taps_source, operands)?
            }
            ("set_base_power_toughness", operands) => {
                set_base_power_toughness(mana_cost, ability.taps_source, operands)?
            }
            ("set_base_power", operands) => {
                set_base_power(mana_cost, ability.taps_source, operands)?
            }
            ("untap_and_prevent_combat_damage", operands) => {
                untap_and_prevent_combat_damage(mana_cost, ability.taps_source, operands)?
            }
            ("change_characteristics", operands) => {
                characteristics::ast(mana_cost, ability, operands)?
            }
            ("self_pump_until_end_of_turn", [power, toughness]) => {
                self_pump(mana_cost, power, toughness)?
            }
            ("target_pump_until_end_of_turn", [power, toughness]) => target_pump(
                mana_cost,
                ability,
                power,
                toughness,
                EffectDuration::UntilEndOfTurn,
            )?,
            ("target_pump_while_source_tapped", [power, toughness]) => target_pump(
                mana_cost,
                ability,
                power,
                toughness,
                EffectDuration::WhileSourceRemainsTapped,
            )?,
            ("gain_control", operands) => {
                control::gain_control(mana_cost, ability.taps_source, operands)?
            }
            (
                "self_pump_and_keyword_choice_until_end_of_turn",
                [power, toughness, keywords @ ..],
            ) => super::activated_keyword_choice::ast(
                mana_cost,
                ability.taps_source,
                power,
                toughness,
                keywords,
            )?,
            ("self_pump_with_delayed_sacrifice", [power, toughness, threshold]) => {
                threshold_self_pump(mana_cost, power, toughness, threshold)?
            }
            ("attached_pump_until_end_of_turn", [power, toughness]) => {
                attached_pump(mana_cost, power, toughness)?
            }
            ("self_grant_keyword_until_end_of_turn", [keyword])
                if rule_key_operand(keyword) == Some("flying") =>
            {
                activated_effects(
                    ordinary_activation(mana_cost, false),
                    Vec::new(),
                    vec![EffectSpec::GrantKeyword {
                        keyword: vizier_content_magic::GrantedKeyword::Flying,
                        recipient: EffectRecipient::Source,
                    }],
                    Some(EffectDuration::UntilEndOfTurn),
                )
            }
            ("grant_keyword_until_end_of_turn", operands) => {
                activated_banding_grant(mana_cost, ability.taps_source, operands)?
            }
            ("self_regenerate", []) => activated_effects(
                ordinary_activation(mana_cost, false),
                Vec::new(),
                vec![EffectSpec::Regenerate {
                    recipient: EffectRecipient::Source,
                    rider: None,
                }],
                None,
            ),
            ("attached_regenerate", []) => activated_effects(
                ordinary_activation(mana_cost, false),
                Vec::new(),
                vec![EffectSpec::Regenerate {
                    recipient: EffectRecipient::AttachedObject,
                    rider: None,
                }],
                None,
            ),
            ("draw_cards", [controller, count])
                if rule_key_operand(controller) == Some("source_controller") =>
            {
                activated_draw(mana_cost, ability, count)?
            }
            ("scry", [count]) => activated_effects(
                ordinary_activation(mana_cost, ability.taps_source),
                Vec::new(),
                vec![super::scry::effect(count)?],
                None,
            ),
            ("surveil", [count]) => activated_effects(
                ordinary_activation(mana_cost, ability.taps_source),
                Vec::new(),
                vec![super::surveil::effect(count)?],
                None,
            ),
            ("look_at_hand", operands) => look_at_hand(mana_cost, ability.taps_source, operands)?,
            ("grant_keyword_and_destroy_next_end_step", operands) => {
                keyword_and_delayed_destroy(mana_cost, ability.taps_source, operands)?
            }
            ("grant_keyword_and_destroy_source_when_target_dies", operands) => {
                keyword_and_target_death_source_destroy(mana_cost, ability.taps_source, operands)?
            }
            ("set_tapped", [target, tapped, permanent_types @ ..])
                if rule_key_operand(target) == Some("target") && !permanent_types.is_empty() =>
            {
                set_tapped_activation(
                    mana_cost,
                    ability.taps_source,
                    boolean_operand(tapped)?,
                    SetTappedRecipient::Target(TargetSpecPredicate::PermanentTypes(
                        permanent_type_operands(permanent_types)?,
                    )),
                    ActivationTiming::Any,
                    ActivationTracking::None,
                )
            }
            ("set_tapped", [source, tapped]) if rule_key_operand(source) == Some("source") => {
                set_tapped_activation(
                    mana_cost,
                    ability.taps_source,
                    boolean_operand(tapped)?,
                    SetTappedRecipient::Source,
                    ActivationTiming::Any,
                    ActivationTracking::None,
                )
            }
            ("set_tapped", operands) if is_attached_untap(operands) => {
                attached_untap(mana_cost, ability.taps_source)?
            }
            (
                "tap_and_restrict_untap_step",
                [target, permanent_types @ .., duration, while_source_tapped],
            ) if rule_key_operand(target) == Some("target")
                && rule_key_operand(duration) == Some("duration")
                && rule_key_operand(while_source_tapped) == Some("while_source_tapped")
                && !permanent_types.is_empty() =>
            {
                activated_effects(
                    ordinary_activation(mana_cost, ability.taps_source),
                    vec![one(TargetSpecPredicate::PermanentTypes(
                        permanent_type_operands(permanent_types)?,
                    ))],
                    vec![
                        EffectSpec::SetTapped {
                            tapped: true,
                            recipient: EffectRecipient::Target,
                        },
                        EffectSpec::ReplacementEffect(
                            vizier_content_magic::ReplacementEffectSpec::UntapDuringControllersUntapStep {
                                recipient: EffectRecipient::Target,
                            },
                        ),
                    ],
                    Some(EffectDuration::WhileSourceRemainsTapped),
                )
            }
            ("counter_target_spell", [target, selector, color])
                if rule_key_operand(target) == Some("target")
                    && rule_key_operand(selector) == Some("spell_color") =>
            {
                activated_effects(
                    ordinary_activation(mana_cost, ability.taps_source),
                    vec![one(TargetSpecPredicate::spell_color(color_operand(color)?))],
                    vec![EffectSpec::CounterTarget(EffectRecipient::Target)],
                    None,
                )
            }
            _ => {
                return Err(ComplianceError::unsupported(
                    "local activated ability is outside the implemented portable vocabulary",
                ));
            }
        },
    )
}
fn activated_draw(
    mana_cost: vizier_content_magic::ManaCostExpr,
    ability: &proto::AbilityDefinition,
    count: &proto::Value,
) -> Result<AbilityAst, ComplianceError> {
    Ok(AbilityAst::ActivatedEffects {
        additional_costs: activated_additional_costs(ability)?,
        activation: ordinary_activation(mana_cost, ability.taps_source),
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::Primitive(EffectPrimitive::Draw {
            count: NumberExpr::Constant(i64::from(positive_u32_operand(
                count,
                "local activated draw count",
            )?)),
            recipient: EffectRecipient::AbilityController,
        })],
        duration: None,
    })
}
fn activated_additional_costs(
    ability: &proto::AbilityDefinition,
) -> Result<Vec<AdditionalCostSpec>, ComplianceError> {
    ability
        .costs
        .iter()
        .map(|cost| {
            if cost.kind == "discard_last_card_drawn_this_turn" && cost.value.is_none() {
                Ok(AdditionalCostSpec::Extension(
                    vizier_content_magic::AdditionalCostExtension::DiscardLastCardDrawnThisTurn,
                ))
            } else if cost.kind == "discard_random_card" && cost.value.is_none() {
                Ok(AdditionalCostSpec::Extension(
                    vizier_content_magic::AdditionalCostExtension::DiscardRandomCards(1),
                ))
            } else if cost.kind == "tap_creatures_total_power" {
                let amount = cost.value.as_ref().ok_or_else(|| {
                    ComplianceError::invalid("crew cost requires a power threshold")
                })?;
                let minimum_power = u16::try_from(integer_operand(amount)?)
                    .ok()
                    .filter(|value| *value > 0)
                    .ok_or_else(|| ComplianceError::invalid("crew threshold is out of range"))?;
                Ok(AdditionalCostSpec::Extension(
                    vizier_content_magic::AdditionalCostExtension::TapCreaturesTotalPower {
                        minimum_power,
                        exclude_source: true,
                    },
                ))
            } else if cost.kind == "discard_chosen_card" && cost.value.is_none() {
                Ok(AdditionalCostSpec::Extension(
                    vizier_content_magic::AdditionalCostExtension::DiscardChosenCard,
                ))
            } else {
                Err(ComplianceError::unsupported(
                    "local activated additional cost is outside the implemented vocabulary",
                ))
            }
        })
        .collect()
}
fn damage_redirection(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: &vizier_content_magic::ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ast = match operation.operation_key.as_str() {
        "redirect_next_damage_from_chosen_source_to_controller" => {
            let [target, creature] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "local chosen-source redirection requires target creature",
                ));
            };
            if rule_key_operand(target) != Some("target")
                || !matches!(
                    creature.kind.as_ref(),
                    Some(proto::value::Kind::CardType(card_type)) if card_type == "creature"
                )
            {
                return Err(ComplianceError::unsupported(
                    "local chosen-source redirection is outside the implemented vocabulary",
                ));
            }
            activated_effects(
                ordinary_activation(mana_cost.clone(), ability.taps_source),
                vec![one(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Creature,
                ]))],
                vec![EffectSpec::Primitive(EffectPrimitive::ReplaceDamage {
                    amount: DamageReplacementAmount::All,
                    recipient: EffectRecipient::Target,
                    source: DamageSourceSpec::Chosen { color: None },
                    outcome: DamageReplacementOutcome::RedirectTo(EffectPlayer::AbilityController),
                })],
                None,
            )
        }
        "redirect_next_damage_from_source_to_owner" => {
            let [amount] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "local source redirection requires one amount",
                ));
            };
            let mut activation = ordinary_activation(mana_cost.clone(), ability.taps_source);
            activation.authority = ActivationAuthority::SourceOwner;
            activated_effects(
                activation,
                Vec::new(),
                vec![EffectSpec::Primitive(EffectPrimitive::ReplaceDamage {
                    amount: DamageReplacementAmount::Next(NumberExpr::Constant(
                        positive_i64_operand(amount, "local source redirection amount")?,
                    )),
                    recipient: EffectRecipient::Source,
                    source: DamageSourceSpec::Any,
                    outcome: DamageReplacementOutcome::RedirectTo(EffectPlayer::SourceOwner),
                })],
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
fn activated_destruction(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: vizier_content_magic::ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ast = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("destroy_target", [target, predicate])
            if rule_key_operand(target) == Some("target")
                && rule_key_operand(predicate) == Some("tapped_creature") =>
        {
            activated_effects(
                ordinary_activation(mana_cost, ability.taps_source),
                vec![one(TargetSpecPredicate::TappedCreature)],
                vec![destroy_target_effect()],
                None,
            )
        }
        ("destroy_target", [target, selector, color])
            if rule_key_operand(target) == Some("target")
                && rule_key_operand(selector) == Some("permanent_color") =>
        {
            activated_effects(
                ordinary_activation(mana_cost, ability.taps_source),
                vec![one(TargetSpecPredicate::PermanentColor(color_operand(
                    color,
                )?))],
                vec![destroy_target_effect()],
                None,
            )
        }
        ("destroy_target", [target, selector, subtype])
            if rule_key_operand(target) == Some("target")
                && rule_key_operand(selector) == Some("permanent_subtype") =>
        {
            activated_effects(
                ordinary_activation(mana_cost, ability.taps_source),
                vec![one(TargetSpecPredicate::PermanentSubtype(
                    target_subtype_operand(subtype)?,
                ))],
                vec![destroy_target_effect()],
                None,
            )
        }
        ("destroy_all", operands) if !operands.is_empty() => activated_effects(
            ordinary_activation(mana_cost, ability.taps_source),
            Vec::new(),
            vec![EffectSpec::DestroyAll {
                selector: permanent_selector_operands(operands)?,
                regeneration_allowed: true,
            }],
            None,
        ),
        _ => return Ok(None),
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    }))
}
fn destroy_target_effect() -> EffectSpec {
    EffectSpec::DestroyObject {
        recipient: EffectRecipient::Target,
        regeneration_allowed: true,
    }
}
fn is_attached_untap(operands: &[proto::Value]) -> bool {
    matches!(
        operands,
        [attached, tapped, controller_turn, once_each_turn]
            if rule_key_operand(attached) == Some("attached")
                && boolean_operand(tapped).ok() == Some(false)
                && rule_key_operand(controller_turn) == Some("controller_turn")
                && rule_key_operand(once_each_turn) == Some("once_each_turn")
    )
}
fn attached_untap(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
) -> Result<AbilityAst, ComplianceError> {
    if !mana_cost.symbols.is_empty() || taps_source {
        return Err(ComplianceError::invalid(
            "local attached untap requires exactly a zero mana cost and no tap cost",
        ));
    }
    Ok(set_tapped_activation(
        mana_cost,
        taps_source,
        false,
        SetTappedRecipient::AttachedObject,
        ActivationTiming::ControllerTurn,
        ActivationTracking::OnceEachTurn,
    ))
}
fn set_tapped_activation(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    tapped: bool,
    recipient: SetTappedRecipient,
    timing: ActivationTiming,
    tracking: ActivationTracking,
) -> AbilityAst {
    let (targets, recipient) = match recipient {
        SetTappedRecipient::Source => (Vec::new(), EffectRecipient::Source),
        SetTappedRecipient::AttachedObject => (Vec::new(), EffectRecipient::AttachedObject),
        SetTappedRecipient::Target(predicate) => (vec![one(predicate)], EffectRecipient::Target),
    };
    let mut activation = ordinary_activation(mana_cost, taps_source);
    activation.timing = timing;
    activation.tracking = tracking;
    activated_effects(
        activation,
        targets,
        vec![EffectSpec::SetTapped { tapped, recipient }],
        None,
    )
}
fn is_chosen_source_prevention(operation: &str) -> bool {
    matches!(
        operation,
        "prevent_next_damage_from_chosen_source" | "prevent_chosen_unblocked_combat_damage"
    )
}

fn self_pump(
    mana_cost: vizier_content_magic::ManaCostExpr,
    power: &proto::Value,
    toughness: &proto::Value,
) -> Result<AbilityAst, ComplianceError> {
    Ok(activated_effects(
        ordinary_activation(mana_cost, false),
        Vec::new(),
        vec![EffectSpec::Pump {
            power: NumberExpr::Constant(integer_operand(power)?),
            toughness: NumberExpr::Constant(integer_operand(toughness)?),
            recipient: EffectRecipient::Source,
        }],
        Some(EffectDuration::UntilEndOfTurn),
    ))
}

fn target_pump(
    mana_cost: vizier_content_magic::ManaCostExpr,
    ability: &proto::AbilityDefinition,
    power: &proto::Value,
    toughness: &proto::Value,
    duration: EffectDuration,
) -> Result<AbilityAst, ComplianceError> {
    Ok(AbilityAst::ActivatedEffects {
        activation: ordinary_activation(mana_cost, ability.taps_source),
        additional_costs: activated_additional_costs(ability)?,
        targets: vec![one(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]))],
        mode_choice: None,
        effects: vec![EffectSpec::Pump {
            power: NumberExpr::Constant(integer_operand(power)?),
            toughness: NumberExpr::Constant(integer_operand(toughness)?),
            recipient: EffectRecipient::Target,
        }],
        duration: Some(duration),
    })
}

fn attached_pump(
    mana_cost: vizier_content_magic::ManaCostExpr,
    power: &proto::Value,
    toughness: &proto::Value,
) -> Result<AbilityAst, ComplianceError> {
    Ok(activated_effects(
        ordinary_activation(mana_cost, false),
        Vec::new(),
        vec![EffectSpec::Pump {
            power: NumberExpr::Constant(integer_operand(power)?),
            toughness: NumberExpr::Constant(integer_operand(toughness)?),
            recipient: EffectRecipient::AttachedObject,
        }],
        Some(EffectDuration::UntilEndOfTurn),
    ))
}

fn threshold_self_pump(
    mana_cost: vizier_content_magic::ManaCostExpr,
    power: &proto::Value,
    toughness: &proto::Value,
    threshold: &proto::Value,
) -> Result<AbilityAst, ComplianceError> {
    let mut activation = ordinary_activation(mana_cost, false);
    activation.tracking = ActivationTracking::ThisAbilityThisTurn;
    Ok(AbilityAst::ActivatedEffects {
        additional_costs: Vec::new(),
        activation,
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![
            EffectSpec::Pump {
                power: NumberExpr::Constant(integer_operand(power)?),
                toughness: NumberExpr::Constant(integer_operand(toughness)?),
                recipient: EffectRecipient::Source,
            },
            EffectSpec::Conditional {
                otherwise: None,
                condition: EffectCondition::AbilityActivationsThisTurnAtLeast(
                    positive_u32_operand(threshold, "local activation threshold")?,
                ),
                effect: Box::new(EffectSpec::ScheduleEffect {
                    boundary: ScheduleBoundaryKind::any(vizier_content_magic::ScheduleStep::End),
                    unless_paid: None,
                    effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                        subject: vizier_content_magic::EffectRecipient::Source,
                        action:
                            vizier_content_magic::ScheduledObjectAction::SacrificeByAbilityController,
                    },
                }),
            },
        ],
        duration: Some(EffectDuration::UntilEndOfTurn),
    })
}

fn look_at_hand(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [target, player] = operands else {
        return Err(ComplianceError::invalid(
            "local hand inspection requires target player",
        ));
    };
    if rule_key_operand(target) != Some("target") || rule_key_operand(player) != Some("player") {
        return Err(ComplianceError::unsupported(
            "local hand inspection is outside the implemented vocabulary",
        ));
    }
    Ok(activated_effects(
        ordinary_activation(mana_cost, taps_source),
        vec![one(TargetSpecPredicate::Player)],
        vec![EffectSpec::Inspect(
            vizier_content_magic::InspectionSubject::TargetHand { random_card: false },
        )],
        None,
    ))
}

fn chosen_source_prevention(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: vizier_content_magic::ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    if operation.operation_key == "prevent_chosen_unblocked_combat_damage" {
        return chosen_unblocked_combat_prevention(index, ability, mana_cost, &operation.operands);
    }
    let operands = operation.operands.as_slice();
    let [source_filter] = operands else {
        return Err(ComplianceError::invalid(
            "local chosen-source prevention requires one source filter",
        ));
    };
    let source = match source_filter.kind.as_ref() {
        Some(proto::value::Kind::Color(_)) => DamageSourceSpec::Chosen {
            color: Some(color_operand(source_filter)?),
        },
        Some(proto::value::Kind::CardType(_)) => {
            DamageSourceSpec::ChosenPermanentType(permanent_type_operand(source_filter)?)
        }
        _ => {
            return Err(ComplianceError::unsupported(
                "local chosen-source prevention filter must be a color or permanent type",
            ));
        }
    };
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: activated_effects(
            ordinary_activation(mana_cost, ability.taps_source),
            Vec::new(),
            vec![EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::All,
                subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
                source,
                kind: PreventedDamageKind::Any,
                rider: DamagePreventionRider::None,
            })],
            None,
        ),
    })
}

fn chosen_unblocked_combat_prevention(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: vizier_content_magic::ManaCostExpr,
    operands: &[proto::Value],
) -> Result<StructuredAbility, ComplianceError> {
    let [unprevented] = operands else {
        return Err(ComplianceError::invalid(
            "local chosen unblocked combat prevention requires one amount",
        ));
    };
    let unprevented = integer_operand(unprevented)?;
    if unprevented < 0 {
        return Err(ComplianceError::invalid(
            "local unprevented damage must be nonnegative",
        ));
    }
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: activated_effects(
            ordinary_activation(mana_cost, ability.taps_source),
            Vec::new(),
            vec![EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::AllBut(NumberExpr::Constant(unprevented)),
                subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
                source: DamageSourceSpec::ChosenUnblockedCreature,
                kind: PreventedDamageKind::Combat,
                rider: DamagePreventionRider::None,
            })],
            None,
        ),
    })
}

fn unblockable(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [target, creature, predicate, maximum] = operands else {
        return Err(ComplianceError::invalid(
            "local unblockable operation requires a typed creature target and power maximum",
        ));
    };
    if rule_key_operand(target) != Some("target")
        || !matches!(
            creature.kind.as_ref(),
            Some(proto::value::Kind::CardType(card_type)) if card_type == "creature"
        )
        || rule_key_operand(predicate) != Some("power_at_most")
    {
        return Err(ComplianceError::unsupported(
            "local unblockable operation is outside the implemented vocabulary",
        ));
    }
    let maximum_power = integer_operand(maximum)?;
    if maximum_power < 0 {
        return Err(ComplianceError::invalid(
            "local unblockable target power maximum must be nonnegative",
        ));
    }
    Ok(activated_effects(
        ordinary_activation(mana_cost, taps_source),
        vec![one(TargetSpecPredicate::CreaturePowerAtMost(maximum_power))],
        vec![EffectSpec::CantBeBlockedUntilEndOfTurn {
            recipient: EffectRecipient::Target,
        }],
        Some(EffectDuration::UntilEndOfTurn),
    ))
}

fn regeneration_prohibition(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [target, creature] = operands else {
        return Err(ComplianceError::invalid(
            "local regeneration prohibition requires a creature target",
        ));
    };
    if rule_key_operand(target) != Some("target")
        || !matches!(
            creature.kind.as_ref(),
            Some(proto::value::Kind::CardType(card_type)) if card_type == "creature"
        )
    {
        return Err(ComplianceError::unsupported(
            "local regeneration prohibition is outside the implemented vocabulary",
        ));
    }
    Ok(activated_effects(
        ordinary_activation(mana_cost, taps_source),
        vec![one(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]))],
        vec![EffectSpec::CantBeRegeneratedUntilEndOfTurn],
        Some(EffectDuration::UntilEndOfTurn),
    ))
}

fn set_base_power_toughness(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [target, creature, other_than_source, power, toughness] = operands else {
        return Err(ComplianceError::invalid(
            "local base power/toughness requires a constrained creature target and two values",
        ));
    };
    if rule_key_operand(target) != Some("target")
        || !matches!(
            creature.kind.as_ref(),
            Some(proto::value::Kind::CardType(card_type)) if card_type == "creature"
        )
        || rule_key_operand(other_than_source) != Some("other_than_source")
    {
        return Err(ComplianceError::unsupported(
            "local base power/toughness target is outside the implemented vocabulary",
        ));
    }
    Ok(AbilityAst::ActivatedEffects {
        activation: ordinary_activation(mana_cost, taps_source),
        additional_costs: Vec::new(),
        targets: vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::PermanentCharacteristics {
                required_types: vec![PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: vizier_content_magic::TargetSpecControllerRelation::Any,
                owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: true,
                comparisons: Vec::new(),
            },
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }],
        mode_choice: None,
        effects: vec![EffectSpec::Primitive(
            EffectPrimitive::SetBaseCharacteristics {
                value: vizier_content_magic::BasePowerToughnessValue::Fixed {
                    power: NumberExpr::Constant(integer_operand(power)?),
                    toughness: Some(NumberExpr::Constant(integer_operand(toughness)?)),
                },
                recipient: EffectRecipient::Target,
            },
        )],
        duration: Some(EffectDuration::UntilEndOfTurn),
    })
}

fn set_base_power(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let (predicate, power) = match operands {
        [target, attacking, power]
            if rule_key_operand(target) == Some("target")
                && rule_key_operand(attacking) == Some("attacking_creature") =>
        {
            (
                TargetSpecPredicate::PermanentCharacteristics {
                    required_types: vec![PermanentType::Creature],
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                    required_keywords: Vec::new(),
                    required_colors: Vec::new(),
                    excluded_types: Vec::new(),
                    excluded_colors: Vec::new(),
                    excluded_supertypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    controller: vizier_content_magic::TargetSpecControllerRelation::Any,
                    owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
                    nontoken: false,
                    attacking: Some(true),
                    exclude_source: false,
                    comparisons: Vec::new(),
                },
                integer_operand(power)?,
            )
        }
        [target, creature, keyword_mode, keyword, power]
            if rule_key_operand(target) == Some("target")
                && matches!(creature.kind.as_ref(), Some(proto::value::Kind::CardType(value)) if value == "creature")
                && rule_key_operand(keyword_mode) == Some("required_keyword") =>
        {
            (
                TargetSpecPredicate::PermanentCharacteristics {
                    required_types: vec![PermanentType::Creature],
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                    required_keywords: vec![granted_keyword_operand(keyword)?],
                    required_colors: Vec::new(),
                    excluded_types: Vec::new(),
                    excluded_colors: Vec::new(),
                    excluded_supertypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    controller: vizier_content_magic::TargetSpecControllerRelation::Any,
                    owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
                    nontoken: false,
                    attacking: None,
                    exclude_source: false,
                    comparisons: Vec::new(),
                },
                integer_operand(power)?,
            )
        }
        [target, creature, keyword_mode, keyword, power]
            if rule_key_operand(target) == Some("target")
                && matches!(creature.kind.as_ref(), Some(proto::value::Kind::CardType(value)) if value == "creature")
                && rule_key_operand(keyword_mode) == Some("excluded_keyword") =>
        {
            (
                TargetSpecPredicate::PermanentWithoutKeyword {
                    required_types: vec![PermanentType::Creature],
                    keyword: granted_keyword_operand(keyword)?,
                },
                integer_operand(power)?,
            )
        }
        _ => {
            return Err(ComplianceError::unsupported(
                "local base-power target is outside the implemented vocabulary",
            ));
        }
    };
    Ok(activated_effects(
        ordinary_activation(mana_cost, taps_source),
        vec![one(predicate)],
        vec![EffectSpec::Primitive(
            EffectPrimitive::SetBaseCharacteristics {
                value: vizier_content_magic::BasePowerToughnessValue::Fixed {
                    power: NumberExpr::Constant(power),
                    toughness: None,
                },
                recipient: EffectRecipient::Target,
            },
        )],
        Some(EffectDuration::UntilEndOfTurn),
    ))
}

fn untap_and_prevent_combat_damage(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [target, attacking] = operands else {
        return Err(ComplianceError::invalid(
            "local combat prevention requires one constrained target",
        ));
    };
    if rule_key_operand(target) != Some("target")
        || rule_key_operand(attacking) != Some("attacking_creature_you_control")
        || !taps_source
    {
        return Err(ComplianceError::unsupported(
            "local combat prevention is outside the implemented vocabulary",
        ));
    }
    Ok(AbilityAst::ActivatedEffects {
        activation: ordinary_activation(mana_cost, taps_source),
        additional_costs: Vec::new(),
        targets: vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::PermanentCharacteristics {
                required_types: vec![PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: vizier_content_magic::TargetSpecControllerRelation::SourceController,
                owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: Some(true),
                exclude_source: false,
                comparisons: Vec::new(),
            },
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }],
        mode_choice: None,
        effects: vec![
            EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::All,
                subject: DamagePreventionSubject::ToAndBy(EffectRecipient::Target),
                source: DamageSourceSpec::Any,
                kind: PreventedDamageKind::Combat,
                rider: DamagePreventionRider::None,
            }),
        ],
        duration: Some(EffectDuration::UntilEndOfTurn),
    })
}

fn keyword_and_delayed_destroy(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [keyword, target, predicate] = operands else {
        return Err(ComplianceError::invalid(
            "local delayed keyword grant requires three typed operands",
        ));
    };
    if rule_key_operand(keyword) != Some("flying")
        || rule_key_operand(target) != Some("target")
        || rule_key_operand(predicate)
            != Some("source_controller_creature_toughness_less_than_source_power")
    {
        return Err(ComplianceError::unsupported(
            "local delayed keyword grant is outside the implemented vocabulary",
        ));
    }
    Ok(AbilityAst::ActivatedEffects {
        additional_costs: Vec::new(),
        activation: ordinary_activation(mana_cost, taps_source),
        targets: vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::PermanentCharacteristics {
                required_types: vec![PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: vizier_content_magic::TargetSpecControllerRelation::SourceController,
                owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons: vec![vizier_content_magic::TargetSpecCharacteristicComparison {
                    target: vizier_content_magic::TargetSpecCharacteristic::Toughness,
                    comparison: vizier_content_magic::TargetSpecComparison::LessThan,
                    source: vizier_content_magic::TargetSpecCharacteristic::Power,
                }],
            },
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }],
        mode_choice: None,
        effects: vec![
            EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Flying,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::ScheduleEffect {
                boundary: ScheduleBoundaryKind::any(vizier_content_magic::ScheduleStep::End),
                unless_paid: None,
                effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                    subject: vizier_content_magic::EffectRecipient::Target,
                    action: vizier_content_magic::ScheduledObjectAction::Destroy {
                        condition: None,
                    },
                },
            },
        ],
        duration: Some(EffectDuration::UntilEndOfTurn),
    })
}

fn keyword_and_target_death_source_destroy(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [keyword, target, creature] = operands else {
        return Err(ComplianceError::invalid(
            "local target-death keyword grant requires three typed operands",
        ));
    };
    if rule_key_operand(keyword) != Some("islandwalk")
        || rule_key_operand(target) != Some("target")
        || permanent_type_operand(creature)? != PermanentType::Creature
    {
        return Err(ComplianceError::unsupported(
            "local target-death keyword grant is outside the implemented vocabulary",
        ));
    }
    Ok(activated_effects(
        ordinary_activation(mana_cost, taps_source),
        vec![one(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]))],
        vec![
            EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Islandwalk,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::CreateDelayedZoneChangeTrigger {
                event: vizier_content_magic::DelayedObjectEvent::ZoneChange {
                    from_zone: AbilityZone::Battlefield,
                    to_zone: AbilityZone::Graveyard,
                },
                subject: EffectRecipient::Target,
                effect: Box::new(EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Source,
                    regeneration_allowed: true,
                }),
            },
        ],
        Some(EffectDuration::UntilEndOfTurn),
    ))
}

fn chosen_discard(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [target, player, timing] = operands else {
        return Err(ComplianceError::invalid(
            "local chosen discard requires three typed operands",
        ));
    };
    if rule_key_operand(target) != Some("target")
        || rule_key_operand(player) != Some("player")
        || rule_key_operand(timing) != Some("controller_turn")
    {
        return Err(ComplianceError::unsupported(
            "local chosen discard is outside the implemented vocabulary",
        ));
    }
    let mut activation = ordinary_activation(mana_cost, taps_source);
    activation.timing = ActivationTiming::ControllerTurn;
    Ok(activated_effects(
        activation,
        vec![one(TargetSpecPredicate::Player)],
        vec![EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
            count: vizier_content_magic::NumberExpr::Constant(1),
            player: vizier_content_magic::EffectRecipient::Target,
            chooser: vizier_content_magic::EffectRecipient::Target,
        })],
        None,
    ))
}
