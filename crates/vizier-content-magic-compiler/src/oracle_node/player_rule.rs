//! Typed player-rule operands for activated ability cost adjustments and casting restrictions.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::context::{Lowered, Lowering, NodeCapability};
use super::vocabulary;
use crate::{
    PermanentType, StaticActivatedAbilityFilter as AbilityFilter, StaticActivatedAbilitySelector,
    StaticActivatedAbilityTargetRelation as TargetRelation,
    StaticGenericCostModification as Modification, StaticObjectRelation,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{Program, RestrictionKind};

/// This runtime restriction combines a spell prohibition and a land
/// prohibition when the two actions have the same printing predicate.
pub(super) fn prohibited_expansion(changes: &[ir::Change]) -> Option<Program> {
    let mut cast = None;
    let mut play = None;
    for change in changes {
        let ir::Change::PlayerRule(ir::PlayerRule::Prohibit(action)) = change else {
            return None;
        };
        if let ir::PlayerAction::CastSpell { from: None, filter } = action
            && cast.is_none()
        {
            cast = Some(vocabulary::original_expansion(filter)?);
        } else if let ir::PlayerAction::PlayLand { from: None, filter } = action
            && play.is_none()
        {
            play = Some(vocabulary::original_expansion(filter)?);
        } else {
            return None;
        }
    }
    let expansion = cast.filter(|value| Some(*value) == play)?;
    Some(crate::compiler_effects::constant_restriction_program(
        vec![i64::try_from(expansion.raw()).ok()?],
        RestrictionKind::CantCastSpellsOrPlayLandsFromOriginalExpansion,
    ))
}

/// "Each opponent can't draw more than one card each turn." and "Each player
/// can't draw more than N cards each turn." (rules 101.2 and 121.1).
pub(super) fn draw_limit(players: &ir::PlayerSet, changes: &[ir::Change]) -> Option<Program> {
    use vizier_content_magic::StaticPlayerReference;
    let [
        ir::Change::PlayerRule(ir::PlayerRule::LimitPerTurn {
            action: ir::PlayerAction::Draw,
            amount: ir::Expr::Constant(maximum),
        }),
    ] = changes
    else {
        return None;
    };
    let subject = if matches!(players, ir::PlayerSet::All) {
        StaticPlayerReference::EachPlayer
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        StaticPlayerReference::Opponents
    } else if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        StaticPlayerReference::SourceController
    } else {
        return None;
    };
    Some(crate::compiler_effects::constant_restriction_program(
        vec![
            subject.runtime_tag(),
            i64::from(u16::try_from(*maximum).ok()?),
        ],
        RestrictionKind::DrawLimitPerTurn,
    ))
}

/// Only the unfiltered action can use the player's total committed casts.
/// A noncreature or zone-specific action needs its own history.
pub(super) fn spell_limit(players: &ir::PlayerSet, changes: &[ir::Change]) -> Option<Program> {
    use vizier_content_magic::SpellLimitSubject;
    let [
        ir::Change::PlayerRule(ir::PlayerRule::LimitPerTurn {
            action:
                ir::PlayerAction::CastSpell {
                    from: None,
                    filter: ir::ObjectFilter::Any,
                },
            amount: ir::Expr::Constant(maximum),
        }),
    ] = changes
    else {
        return None;
    };
    let subject = if matches!(players, ir::PlayerSet::All) {
        SpellLimitSubject::EachPlayer
    } else if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        SpellLimitSubject::Controller
    } else if matches!(players, ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(source)) if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        SpellLimitSubject::EnchantedPlayer
    } else {
        return None;
    };
    Some(crate::compiler_effects::constant_restriction_program(
        vec![
            subject.runtime_tag(),
            i64::from(u16::try_from(*maximum).ok()?),
        ],
        RestrictionKind::SpellLimitPerTurn,
    ))
}

/// Player-rule operand implemented by the draw-step replacement restriction.
pub(super) fn draw_step_attack_exception(rule: &ir::PlayerRule) -> bool {
    matches!(rule, ir::PlayerRule::AttackedOnlyBy(filter)
        if super::filter::flying_or_islandwalking_creatures(filter))
}

/// The runtime's optional payment operands install a separate permission.
/// A zero-sized initial shield has no effect, leaving this instruction
/// independent of any earlier shield and its remaining amount.
pub(super) fn prevention_payment(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    operation: &ir::Operation,
    effect: &super::continuous::Effect<'_>,
    rule: &ir::PlayerRule,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Slot("prevention payment permission"),
        )
    };
    if let Some(lowered) = super::play_grant::zone_action(lowering, scope, operation, effect, rule)
    {
        return lowered;
    }
    if let Some(lowered) = super::play_grant::limited_action(lowering, scope, effect, rule) {
        return lowered;
    }
    // A special action without a payment is a permission of its own, not a
    // prevention payment.
    if let ir::PlayerRule::SpecialAction {
        cost: None, limit, ..
    } = rule
    {
        let gap = if limit.is_some() {
            "use limit of a permission that a resolution makes"
        } else {
            "special action without a payment that a resolution makes"
        };
        return Err(lowering.refuse("PlayerRule", rule, NodeCapability::Engine(gap)));
    }
    let ir::PlayerRule::SpecialAction {
        body,
        cost: Some(cost),
        limit: None,
        during: None,
        instant_speed: true,
    } = rule
    else {
        return Err(refuse(lowering));
    };
    if !matches!(scope.resolution, super::bindings::Resolution::Spell)
        || !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(
            effect.affected,
            ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        || !matches!(effect.duration, ir::Duration::EndOfTurn)
        || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("prevention payment scope"),
        ));
    }
    let (ir::Operand::List(programs), ir::Operand::List(costs)) = (body.as_ref(), cost.as_ref())
    else {
        return Err(refuse(lowering));
    };
    let ([ir::Operand::Program(program)], [cost]) = (programs.as_slice(), costs.as_slice()) else {
        return Err(refuse(lowering));
    };
    let cost = vocabulary::generic_mana_operand(cost)
        .filter(|cost| *cost > 0)
        .ok_or_else(|| refuse(lowering))?;
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateReplacement {
                    event,
                    limit,
                    duration,
                    body,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return Err(refuse(lowering));
    };
    let ir::ReplacementEvent::Damage(damage) = event else {
        return Err(refuse(lowering));
    };
    let ir::DamageRecipients::Target { slot, index } = &damage.recipients else {
        return Err(refuse(lowering));
    };
    let ir::ReplacementLimit::TotalDamage(ir::Expr::Constant(amount)) = limit else {
        return Err(refuse(lowering));
    };
    if *amount <= 0
        || !matches!(duration, ir::Duration::EndOfTurn)
        || !super::replacement::covers_each_damage(&damage.grouping)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
        || !matches!(damage.source_kind, ir::ObjectKind::Any)
        || !matches!(damage.sources, ir::ObjectFilter::Any)
        || !matches!(damage.kind, ir::DamageKind::Any)
        || !matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::ModifyEvent {
                    change: ir::EventChange::PreventDamage(ir::DamagePrevention::All)
                },
                ..
            }]
        )
    {
        return Err(refuse(lowering));
    }
    let target = super::objects::lower_object(
        lowering,
        scope,
        &ir::ObjectRef::Target {
            slot: slot.clone(),
            index: *index,
        },
    )?;
    if !matches!(
        target.value_type,
        vizier_rules::ValueType::Target
            | vizier_rules::ValueType::Player
            | vizier_rules::ValueType::Object
    ) {
        return Err(refuse(lowering));
    }
    let target = super::objects::as_target(scope, target);
    let zero = scope.emitter.constant(0);
    let cost = scope.emitter.constant(i64::from(cost));
    let amount = scope.emitter.constant(*amount);
    super::operation::apply(
        scope,
        vizier_rules::ActionKind::CreatePreventionShield,
        vec![target, zero, cost, amount],
        1,
    );
    Ok(())
}

/// Lower an activation cost rule after the player-rule dispatcher has selected it.
/// Only scopes represented by the runtime restriction are admitted.
pub(super) fn activation_cost(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    abilities: &ir::ObjectFilter,
    change: &ir::ActivationCostChange,
    floor: Option<i64>,
) -> Lowered<Program> {
    // The scopes that have their own restriction keep it, so that their
    // program hashes do not change.
    if let Some(program) = lowering
        .trial(|lowering| fixed_activation_cost(lowering, players, abilities, change, floor))
    {
        return Ok(program);
    }
    super::activation_scope::lower(lowering, players, abilities, change, floor)
}

fn fixed_activation_cost(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    abilities: &ir::ObjectFilter,
    change: &ir::ActivationCostChange,
    floor: Option<i64>,
) -> Lowered<Program> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ActivationCostChange",
            change,
            NodeCapability::Engine("no cost program states this change of an activation cost"),
        )
    };
    let controller = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    let everyone = matches!(players, ir::PlayerSet::All);
    if let ir::ActivationCostChange::Additional(cost) = change {
        if everyone
            && matches!(abilities, ir::ObjectFilter::Any)
            && floor.is_none()
            && lowering.battlefield_only()
            && super::cost::repeated_swamp_sacrifice(cost)
                == Some(super::cost::SwampSacrificeCount::ActivationCost)
        {
            return Ok(crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::ActivatedAbilitySacrificeSwampPerBlackManaSymbol,
            ));
        }
        return Err(refuse(lowering));
    }
    let (amount, reduction) = match change {
        ir::ActivationCostChange::Increase(value) => {
            (vocabulary::generic_mana_operand(value), false)
        }
        ir::ActivationCostChange::Reduce(value) => (reduction_amount(value), true),
        ir::ActivationCostChange::Additional(..) | ir::ActivationCostChange::ReduceX { .. } => {
            return Err(refuse(lowering));
        }
    };
    let amount = amount.filter(|n| *n > 0).ok_or_else(|| refuse(lowering))?;
    let minimum = match floor {
        None => 0,
        Some(n) => u32::try_from(n).map_err(|_| refuse(lowering))?,
    };
    if !reduction && floor.is_some() {
        return Err(refuse(lowering));
    }
    if controller
        && matches!(abilities, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::OnStack(ir::StackTrait::Mana)))
    {
        if reduction && minimum == 1 {
            return Ok(crate::compiler_effects::constant_restriction_program(
                vec![i64::from(amount)],
                RestrictionKind::NonmanaActivationCostReduction,
            ));
        }
        return Err(refuse(lowering));
    }
    let modification = if reduction {
        Modification::Reduce {
            amount,
            minimum_total_mana: minimum,
        }
    } else {
        Modification::Increase(amount)
    };
    let mut selector = StaticActivatedAbilitySelector {
        color: None,
        permanent_type: PermanentType::Artifact,
        object_relation: StaticObjectRelation::Any,
        target_relation: TargetRelation::Any,
        ability_filter: AbilityFilter::Any,
    };
    if everyone {
        let ir::ObjectFilter::AbilityOf(filter) = abilities else {
            return Err(refuse(lowering));
        };
        if matches!(filter.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(source)) if matches!(source.as_ref(), ir::ObjectRef::Source))
        {
            selector.permanent_type = lowering.host_type().ok_or_else(|| refuse(lowering))?;
            selector.object_relation = StaticObjectRelation::AttachedToSource;
        } else if let ir::ObjectFilter::AllOf(parts) = filter.as_ref() {
            if parts.len() != 3 {
                return Err(refuse(lowering));
            }
            let mut kind = None;
            let mut color = None;
            let mut battlefield = false;
            for part in parts {
                if let ir::ObjectFilter::CardType(value) = part {
                    kind = vocabulary::permanent_type(value);
                } else if let ir::ObjectFilter::Color(value) = part {
                    color = vocabulary::color(lowering, value)?;
                } else if matches!(
                    part,
                    ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
                ) {
                    battlefield = true;
                } else {
                    return Err(refuse(lowering));
                }
            }
            selector.permanent_type = kind.ok_or_else(|| refuse(lowering))?;
            selector.color = Some(color.ok_or_else(|| refuse(lowering))?);
            if !battlefield || reduction {
                return Err(refuse(lowering));
            }
        } else {
            return Err(refuse(lowering));
        }
    } else if controller && reduction && floor.is_none() {
        let ir::ObjectFilter::AllOf(parts) = abilities else {
            return Err(refuse(lowering));
        };
        if parts.len() != 2 || !parts.iter().any(|part| matches!(part, ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::Equip))))
            || !parts.iter().any(|part| matches!(part, ir::ObjectFilter::TargetsAny(targets) if matches!(targets.as_ref(), ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))))) {
            return Err(refuse(lowering));
        }
        selector.target_relation = TargetRelation::TargetsSource;
        selector.ability_filter = AbilityFilter::Equip;
    } else {
        return Err(refuse(lowering));
    }
    Ok(
        crate::compiler_static::static_activated_ability_cost_modifier_program(
            selector,
            modification,
        ),
    )
}

pub(super) fn reduction_amount(value: &ir::Operand) -> Option<u32> {
    let value = if let ir::Operand::List(items) = value {
        let [one] = items.as_slice() else {
            return None;
        };
        one
    } else {
        value
    };
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = value
    else {
        return None;
    };
    let [ir::Operand::Integer(amount)] = operands.as_slice() else {
        return None;
    };
    if family != "CostReductionSymbol" || form != "CostReduceGeneric" {
        return None;
    }
    u32::try_from(*amount).ok()
}

/// The conditional restriction is intrinsically scoped to opponents during the
/// source controller's turn. The caller must pass the enclosing condition.
pub(super) fn opponents_turn_prohibition(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    players: &ir::PlayerSet,
    action: &ir::PlayerAction,
) -> Lowered<Program> {
    if matches!(
        condition,
        ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController)
    ) && matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) && matches!(
        action,
        ir::PlayerAction::CastSpell {
            filter: ir::ObjectFilter::Any,
            from: None
        }
    ) {
        Ok(crate::compiler_effects::constant_restriction_program(
            vec![],
            RestrictionKind::OpponentsCantCastSpellsDuringControllersTurn,
        ))
    } else {
        Err(lowering.refuse(
            "PlayerAction",
            action,
            NodeCapability::Slot("conditional casting prohibition"),
        ))
    }
}

/// The attached creature's controller is read live from the selected object.
pub(super) fn attached_controller_prohibition(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    action: &ir::PlayerAction,
) -> Lowered<super::NodeStatic> {
    if lowering.host_type() != Some(PermanentType::Creature)
        || !matches!(players, ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)) if matches!(object.as_ref(), ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source)))
    {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Slot("attached creature controller"),
        ));
    }
    let ir::PlayerAction::CastSpell {
        filter: ir::ObjectFilter::CardType(card_type),
        from: None,
    } = action
    else {
        return Err(lowering.refuse(
            "PlayerAction",
            action,
            NodeCapability::Slot("attached controller spell prohibition"),
        ));
    };
    let kind = vocabulary::permanent_type(card_type).ok_or_else(|| {
        lowering.refuse(
            "PlayerAction",
            action,
            NodeCapability::Slot("permanent spell type"),
        )
    })?;
    let program = crate::compiler_effects::constant_restriction_program(
        vec![i64::from(kind.runtime_bit())],
        RestrictionKind::CantCastSpellsWithPermanentType,
    );
    Ok(super::static_ability::selected_contribution(
        crate::compiler_static::attached_creature_selector(Vec::new()),
        program,
        vec![],
        false,
    ))
}

/// "Reveal the first card you draw each turn", or each of your turns (rule
/// 607.2), which the player may decline where the line says "you may". No other
/// player and no other draw is revealed.
pub(super) fn reveal_first_draw(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    turns: &ir::PlayerSet,
    optional: bool,
) -> Lowered<Program> {
    let you =
        |set: &ir::PlayerSet| matches!(set, ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let each_turn = matches!(turns, ir::PlayerSet::All);
    let kind = if optional {
        each_turn.then_some(RestrictionKind::MayRevealFirstDrawEachTurn)
    } else if each_turn {
        Some(RestrictionKind::RevealFirstDrawEachTurn)
    } else {
        you(turns).then_some(RestrictionKind::RevealFirstDrawOnOwnTurns)
    };
    if let Some(kind) = kind.filter(|_| you(players) && lowering.battlefield_only()) {
        return Ok(super::mechanic_cast::restriction(kind, &[]));
    }
    Err(lowering.refuse(
        "PlayerRule",
        rule,
        NodeCapability::Engine("no draw reveals the card of this player set"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_content_magic::{StaticCostModifier, decode_static_cost_modifier};

    fn reduction(n: i64) -> ir::ActivationCostChange {
        serde_json::from_value(serde_json::json!({"Reduce":{"kind":"List","args":[{"kind":"Term","args":{"family":"CostReductionSymbol","form":"CostReduceGeneric","operands":[{"kind":"Integer","args":n}]}}]}})).unwrap()
    }
    fn nonmana() -> ir::ObjectFilter {
        ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::OnStack(ir::StackTrait::Mana)))
    }
    #[test]
    fn activation_cost_nonmana_metadata_and_refusals() {
        let player = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
        let ability = nonmana();
        let change = reduction(2);
        let program = activation_cost(
            &mut Lowering::default(),
            &player,
            &ability,
            &change,
            Some(1),
        )
        .unwrap();
        assert_eq!(
            decode_static_cost_modifier(&program),
            Ok(StaticCostModifier::ControllerNonmanaActivationReduction { generic: 2 })
        );
        // Another floor or payer has no restriction of its own: the general
        // adjustment holds it.
        let others = [
            (&player, None),
            (&player, Some(2)),
            (&ir::PlayerSet::All, Some(1)),
        ];
        for (players, floor) in others {
            let program =
                activation_cost(&mut Lowering::default(), players, &ability, &change, floor)
                    .unwrap();
            assert!(matches!(
                decode_static_cost_modifier(&program),
                Ok(StaticCostModifier::ActivationAdjustment {
                    class: vizier_content_magic::ActivationClass::Nonmana,
                    ..
                })
            ));
        }
        assert!(
            activation_cost(
                &mut Lowering::default(),
                &player,
                &ability,
                &change,
                Some(-1)
            )
            .is_err()
        );
        assert!(
            activation_cost(
                &mut Lowering::default(),
                &player,
                &ability,
                &reduction(0),
                Some(1)
            )
            .is_err()
        );
    }
    #[test]
    fn activation_cost_equip_normal_path_and_metadata() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let mut source = super::super::tests::probe_source(
            "Creature",
            "Equip abilities you activate that target this creature cost {2} less to activate.",
        );
        source.power = Some("2".into());
        source.toughness = Some("2".into());
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::super::CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        let program = &card.abilities[0].program;
        let expected = StaticCostModifier::ActivatedAbility {
            selector: StaticActivatedAbilitySelector {
                color: None,
                permanent_type: PermanentType::Artifact,
                object_relation: StaticObjectRelation::Any,
                target_relation: TargetRelation::TargetsSource,
                ability_filter: AbilityFilter::Equip,
            },
            modification: Modification::Reduce {
                amount: 2,
                minimum_total_mana: 0,
            },
        };
        assert_eq!(decode_static_cost_modifier(program), Ok(expected));
        assert!(card.abilities[0].spec.effects.is_empty());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
    #[test]
    fn activation_cost_source_filters_and_attached_floor() {
        use oracle_ir_grammar::model::mtg_types::CardType;
        let increase: ir::ActivationCostChange = serde_json::from_value(serde_json::json!({"Increase":{"kind":"Term","args":{"family":"ManaSymbol","form":"ManaCostGeneric","operands":[{"kind":"Integer","args":3}]}}})).unwrap();
        let source = ir::ObjectFilter::AbilityOf(Box::new(ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::CardType(CardType::Enchantment),
            ir::ObjectFilter::Color(ir::ManaColor::White),
            ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield)),
        ])));
        let program = activation_cost(
            &mut Lowering::default(),
            &ir::PlayerSet::All,
            &source,
            &increase,
            None,
        )
        .unwrap();
        let expected = StaticCostModifier::ActivatedAbility {
            selector: StaticActivatedAbilitySelector {
                color: Some(crate::ManaColor::White),
                permanent_type: PermanentType::Enchantment,
                object_relation: StaticObjectRelation::Any,
                target_relation: TargetRelation::Any,
                ability_filter: AbilityFilter::Any,
            },
            modification: Modification::Increase(3),
        };
        assert_eq!(decode_static_cost_modifier(&program), Ok(expected));
        assert!(
            activation_cost(
                &mut Lowering::default(),
                &ir::PlayerSet::All,
                &source,
                &increase,
                Some(1)
            )
            .is_err()
        );
        let attached = ir::ObjectFilter::AbilityOf(Box::new(ir::ObjectFilter::SameObject(
            ir::ObjectRef::AttachedTo(Box::new(ir::ObjectRef::Source)),
        )));
        let mut lowering = Lowering::default();
        lowering.host = Some(super::super::context::Host::Typed(PermanentType::Artifact));
        let program = activation_cost(
            &mut lowering,
            &ir::PlayerSet::All,
            &attached,
            &reduction(2),
            Some(1),
        )
        .unwrap();
        assert_eq!(
            decode_static_cost_modifier(&program),
            Ok(StaticCostModifier::ActivatedAbility {
                selector: StaticActivatedAbilitySelector {
                    color: None,
                    permanent_type: PermanentType::Artifact,
                    object_relation: StaticObjectRelation::AttachedToSource,
                    target_relation: TargetRelation::Any,
                    ability_filter: AbilityFilter::Any
                },
                modification: Modification::Reduce {
                    amount: 2,
                    minimum_total_mana: 1
                },
            })
        );
        assert!(
            activation_cost(
                &mut Lowering::default(),
                &ir::PlayerSet::All,
                &attached,
                &reduction(2),
                Some(1)
            )
            .is_err()
        );
    }
    #[test]
    fn attached_controller_cast_filter_requires_creature_host() {
        use oracle_ir_grammar::model::mtg_types::CardType;
        let players = ir::PlayerSet::One(ir::PlayerRef::ControllerOf(Box::new(
            ir::ObjectRef::AttachedTo(Box::new(ir::ObjectRef::Source)),
        )));
        let action = ir::PlayerAction::CastSpell {
            filter: ir::ObjectFilter::CardType(CardType::Creature),
            from: None,
        };
        let mut lowering = Lowering::default();
        lowering.host = Some(super::super::context::Host::Typed(PermanentType::Creature));
        let result = attached_controller_prohibition(&mut lowering, &players, &action).unwrap();
        assert_eq!(
            result.program,
            crate::compiler_effects::constant_restriction_program(
                vec![i64::from(PermanentType::Creature.runtime_bit())],
                RestrictionKind::CantCastSpellsWithPermanentType
            )
        );
        assert!(result.contribution.is_some());
        assert!(
            attached_controller_prohibition(&mut Lowering::default(), &players, &action).is_err()
        );
        assert!(
            attached_controller_prohibition(&mut lowering, &ir::PlayerSet::All, &action).is_err()
        );
    }
    #[test]
    fn spell_limit_requires_an_unfiltered_cast_count_and_ordered_inputs() {
        use oracle_ir_grammar::model::mtg_types::CardType;
        use vizier_content_magic::{
            SpellLimitSubject, StaticRestriction, decode_static_restriction,
        };
        let limit = |filter, n| {
            ir::Change::PlayerRule(ir::PlayerRule::LimitPerTurn {
                action: ir::PlayerAction::CastSpell { filter, from: None },
                amount: ir::Expr::Constant(n),
            })
        };
        let rule = limit(ir::ObjectFilter::Any, 1);
        let mut program = spell_limit(
            &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            std::slice::from_ref(&rule),
        )
        .unwrap();
        assert_eq!(
            decode_static_restriction(&program),
            Ok(StaticRestriction::SpellLimitPerTurn {
                subject: SpellLimitSubject::Controller,
                maximum: 1
            })
        );
        let vizier_rules::Operation::EmitRestriction { inputs, .. } = &mut program.operations[2]
        else {
            panic!("missing spell limit")
        };
        inputs.swap(0, 1);
        assert!(decode_static_restriction(&program).is_err());
        let all = ir::PlayerSet::All;
        assert!(
            spell_limit(
                &all,
                &[limit(ir::ObjectFilter::CardType(CardType::Creature), 1)]
            )
            .is_none()
        );
        assert!(spell_limit(&all, &[limit(ir::ObjectFilter::Any, -1)]).is_none());
        assert!(spell_limit(&all, &[rule.clone(), rule]).is_none());
    }

    #[test]
    fn prohibition_requires_exact_scope_and_turn() {
        let action = ir::PlayerAction::CastSpell {
            filter: ir::ObjectFilter::Any,
            from: None,
        };
        let players = ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController);
        let condition = ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController);
        let program =
            opponents_turn_prohibition(&mut Lowering::default(), &condition, &players, &action)
                .unwrap();
        assert_eq!(
            program,
            crate::compiler_effects::constant_restriction_program(
                vec![],
                RestrictionKind::OpponentsCantCastSpellsDuringControllersTurn
            )
        );
        assert!(
            opponents_turn_prohibition(
                &mut Lowering::default(),
                &condition,
                &ir::PlayerSet::All,
                &action
            )
            .is_err()
        );
        let typed = ir::PlayerAction::CastSpell {
            filter: ir::ObjectFilter::CardType(
                oracle_ir_grammar::model::mtg_types::CardType::Creature,
            ),
            from: None,
        };
        assert!(
            opponents_turn_prohibition(&mut Lowering::default(), &condition, &players, &typed)
                .is_err()
        );
    }
}
