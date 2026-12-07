//! Combat declaration limits and optional damage assignment.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{
    BlockPowerRestriction, CombatParticipationRole, EffectSpec, PermanentType,
    StaticPermanentEffect, StaticRuleEffect, ability_spec::static_effect_ast,
};

use super::{Lowered, aura, payment, permanents, static_rules::power_at_least};

pub(super) fn source_entry_attack_requirement(ability: &ir::Ability) -> Option<Lowered> {
    use ir::{Count, Expr, ObjectFilter, ObjectKind, ObjectRef, PlayerRef, PlayerSet};
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = super::without_presentation(ability)
    else {
        return None;
    };
    let [creature, opponent] = announcement.targets.as_slice() else {
        return None;
    };
    if !super::is_source_entry(event)
        || announcement.modes.is_some()
        || ![creature, opponent]
            .into_iter()
            .enumerate()
            .all(|(slot, target)| {
                usize::from(target.slot.0) == slot
                    && matches!(target.count, Count::Exactly(Expr::Constant(1)))
                    && target.chooser.is_none()
                    && target.distribute.is_none()
                    && target.constraints.is_empty()
            })
        || !super::target_domain(creature, &ObjectKind::Permanent, ir::EventZone::Battlefield)
        || !matches!(creature.filter, ObjectFilter::CardType(CardType::Creature))
        || creature.players.is_some()
        || !matches!(opponent.kind, ir::TargetKind::Player)
        || !matches!(opponent.filter, ObjectFilter::Any)
        || !matches!(
            opponent.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            })),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
        source: ObjectRef::Source,
    } = super::single_operation(body)?
    else {
        return None;
    };
    if !matches!(
        changes.as_slice(),
        [ir::Change::Rule(ir::RuleChange::RequireCombat {
            action: ir::ObjectAction::Attack(ir::AttackDefenders::Players(PlayerSet::One(
                PlayerRef::Target {
                    slot: ir::TargetSlot(1),
                    index: 0
                }
            ),)),
            amount: ir::RequirementAmount::AtLeast(Expr::Constant(1)),
        })]
    ) {
        return None;
    }
    crate::compiler_attack_player::source_entry_requirement()
}

pub(super) fn source(changes: &[ir::Change]) -> Option<Lowered> {
    use ir::{Change::Rule, CombatRole, Comparison, Expr, ObjectAction, ObjectFilter, RuleChange};
    let (effect, syntax, mechanic) = match changes {
        [
            Rule(RuleChange::BlockCapacity(ir::BlockCapacity::Additional(Expr::Constant(
                additional,
            )))),
        ] => (
            EffectSpec::StaticAdditionalBlockCapacity(positive(*additional)?),
            "static.additional_block_capacity",
            "combat.additional_block_capacity",
        ),
        [Rule(RuleChange::BlockCapacity(ir::BlockCapacity::Unlimited))] => (
            EffectSpec::CanBlockAnyNumber,
            "static.block_any_number",
            "combat.block_any_number",
        ),
        [Rule(RuleChange::CombatDamage(ir::CombatDamageRule::AsUnblocked { optional: true }))] => (
            EffectSpec::StaticEffectDiscardMayTopdeck(
                StaticRuleEffect::MayAssignCombatDamageAsUnblocked,
            ),
            "static.may_assign_combat_damage_as_unblocked",
            "combat.assignment_permission",
        ),
        [
            Rule(RuleChange::CombatGroup {
                role: CombatRole::BlockedAttacker,
                participants: ObjectFilter::Any,
                others_only: false,
                comparison: Comparison::LessOrEqual,
                amount: Expr::Constant(1),
            }),
        ] => (
            EffectSpec::StaticEffectDiscardMayTopdeck(StaticRuleEffect::CantBeBlockedByMoreThanOne),
            "static.cant_be_blocked_by_more_than_one",
            "combat.blocker_count_prohibition",
        ),
        // A legal blocker is already a creature. The export spells that out
        // in a second predicate for this minimum declaration size.
        [
            Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(ObjectFilter::Not(excluded)))),
            Rule(RuleChange::CombatGroup {
                role: CombatRole::BlockedAttacker,
                participants: ObjectFilter::CardType(CardType::Creature),
                others_only: false,
                comparison: Comparison::GreaterOrEqual,
                amount: Expr::Constant(3),
            }),
        ] if matches!(
            excluded.as_ref(),
            ObjectFilter::CardType(CardType::Creature)
        ) =>
        {
            (
                EffectSpec::StaticEffectDiscardMayTopdeck(
                    StaticRuleEffect::CantBeBlockedExceptByThreeOrMore,
                ),
                "static.minimum_three_blockers",
                "combat.blocker_count_prohibition",
            )
        }
        [
            Rule(RuleChange::RequireCombat {
                action: ObjectAction::BeBlocked(ObjectFilter::AllOf(filters)),
                amount: ir::RequirementAmount::Each,
            }),
        ] if matches!(
            filters.as_slice(),
            [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::HasKeyword(ir::Keyword::Flying)
            ] | [
                ObjectFilter::HasKeyword(ir::Keyword::Flying),
                ObjectFilter::CardType(CardType::Creature)
            ]
        ) =>
        {
            return Some(crate::compiler_static_flying_blocking::require_all_flying());
        }
        [Rule(RuleChange::Prohibit(ObjectAction::Block(filter)))] => block_power_limit(filter)?,
        [
            Rule(RuleChange::CombatCost {
                action: ObjectAction::Attack(ir::AttackDefenders::Any),
                payer: ir::PlayerRef::DeclaringPlayer,
                cost,
            }),
        ] => {
            let (count, subtype) = payment::basic_land_sacrifice(cost)?;
            let land_type = crate::BasicLandType::ALL
                .into_iter()
                .find(|kind| kind.oracle_name() == subtype)?;
            return Some(
                crate::compiler_static::attack_unless_sacrifices_basic_lands(count, land_type),
            );
        }
        [
            Rule(RuleChange::CombatCost {
                action: ObjectAction::Block(filter),
                payer: ir::PlayerRef::DeclaringPlayer,
                cost,
            }),
        ] => (
            EffectSpec::StaticBlockPowerRestriction(
                BlockPowerRestriction::MinimumPowerUnlessPaid {
                    minimum_power: creature_power_threshold(filter)?,
                    generic_cost: generic_payment(cost)?,
                },
            ),
            "static.cant_block_power_at_least_unless_paid",
            "combat.block_power_restriction_payment",
        ),
        [
            Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(ObjectFilter::Subtype(
                SubType::Wall,
            )))),
        ] => (
            EffectSpec::StaticCantBeBlockedByWalls(crate::ability_spec::BlockProhibition::Walls),
            "static.cant_be_blocked_by_walls",
            "combat.blocker_subtype_prohibition",
        ),
        [Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(filter)))] => {
            return source_blockers(filter);
        }
        [Rule(RuleChange::MayExert(Some(exert)))] => {
            let ir::Operand::Program(body) = exert.as_ref() else {
                return None;
            };
            return exert_as_attacker(body);
        }
        [Rule(RuleChange::CantAttackDefenderIf(condition))] => (
            EffectSpec::AttackIfDefenderControlsUntappedCreaturePowerAtLeast(
                untapped_defender_creature_power(condition)?,
            ),
            "static.cant_attack_if_defender_controls_untapped_creature_power_at_least",
            "combat.attack_untapped_creature_power_restriction",
        ),
        [attack, block]
            if matches!(companion_role(attack), Some(CombatRole::Attacker))
                && matches!(companion_role(block), Some(CombatRole::Blocker)) =>
        {
            return Some(crate::compiler_attack_requirement::attack_or_block_with_companion());
        }
        [change] => {
            let (role, minimum) = participation(change)?;
            return Some(crate::compiler_attack_requirement::combat_participation(
                role, minimum,
            ));
        }
        _ => return None,
    };
    Some((static_effect_ast(effect), syntax, mechanic))
}

fn block_power_limit(
    filter: &ir::ObjectFilter,
) -> Option<(EffectSpec, &'static str, &'static str)> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Color};
    if let AllOf(filters) = filter
        && let [Type(CardType::Creature), Color(color), power] = filters.as_slice()
    {
        return Some((
            EffectSpec::StaticBlockPowerRestriction(BlockPowerRestriction::MinimumPowerForColor {
                minimum_power: power_at_least(power)?,
                color: super::color(color)?,
            }),
            "static.cant_block_color_power_at_least",
            "combat.block_color_power_restriction",
        ));
    }
    Some((
        EffectSpec::StaticBlockPowerRestriction(BlockPowerRestriction::MinimumPower(
            creature_power_threshold(filter)?,
        )),
        "static.cant_block_power_at_least",
        "combat.block_power_restriction",
    ))
}

fn exert_as_attacker(body: &ir::Program) -> Option<Lowered> {
    use crate::NumberExpr;
    use ir::{Expr::Constant, ObjectRef::Source};
    let (ast, mechanic) = match super::single_operation(body)? {
        ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: Constant(count),
        } => (
            crate::compiler_exert::draw_attack(u32::from(super::spell_program::bounded_count(
                *count,
            )?)),
            "exert.attack_draw",
        ),
        ir::Operation::CreateContinuousEffect {
            source: Source,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(Source)),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::Snapshot,
        } => {
            let [
                ir::Change::Pump {
                    power: Constant(power),
                    toughness: Constant(toughness),
                },
            ] = changes.as_slice()
            else {
                return None;
            };
            (
                crate::compiler_triggers::source_combat_pump::source_attack_pump(
                    NumberExpr::Constant(*power),
                    NumberExpr::Constant(*toughness),
                ),
                "modify.source_power_toughness_combat_attack_eot",
            )
        }
        _ => return None,
    };
    crate::compiler_exert::attack_trigger(ast, mechanic)
}

fn source_blockers(filter: &ir::ObjectFilter) -> Option<Lowered> {
    use ir::ObjectFilter as Filter;
    if let Filter::Not(allowed) = filter
        && let Filter::AnyOf(filters) = allowed.as_ref()
        && matches!(filters.as_slice(),
            [Filter::Subtype(SubType::Wall), flying] | [flying, Filter::Subtype(SubType::Wall)]
            if only_flying_creatures(flying))
    {
        return Some((
            static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
                StaticRuleEffect::BlockableOnlyByWallsOrFlying,
            )),
            "static.blockable_only_by_walls_or_flying",
            "combat.blocker_qualification",
        ));
    }
    if matches!(with_creature_type(filter), Some(Filter::Not(excluded))
        if matches!(excluded.as_ref(), Filter::Subtype(SubType::Wall)))
    {
        let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
        selector.object_relation = crate::StaticObjectRelation::Source;
        return Some((
            static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                selector,
                effects: vec![StaticPermanentEffect::BlockableOnlyByWalls],
            }),
            "static.blockable_only_by_walls",
            "combat.blockable_only_by_walls",
        ));
    }
    if let Some(Filter::Property {
        property: ir::Property::Power,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::Constant(maximum),
            },
    }) = with_creature_type(filter)
    {
        return Some((
            static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
                StaticRuleEffect::CantBeBlockedByBlockerPowerAtMost(*maximum),
            )),
            "static.cant_be_blocked_by_blocker_power_at_most",
            "combat.blocker_power_prohibition",
        ));
    }
    Some((
        static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::CantBeBlockedByBlockerPowerAtLeast(creature_power_threshold(filter)?),
        )),
        "static.cant_be_blocked_by_blocker_power_at_least",
        "combat.blocker_power_prohibition",
    ))
}

fn only_flying_creatures(filter: &ir::ObjectFilter) -> bool {
    matches!(
        with_creature_type(filter),
        Some(ir::ObjectFilter::HasKeyword(ir::Keyword::Flying))
    )
}

fn creature_power_threshold(filter: &ir::ObjectFilter) -> Option<i64> {
    power_at_least(with_creature_type(filter)?)
}

fn with_creature_type(filter: &ir::ObjectFilter) -> Option<&ir::ObjectFilter> {
    use ir::ObjectFilter as Filter;
    let Filter::AllOf(filters) = filter else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), power]
    | [power, Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    Some(power)
}

fn untapped_defender_creature_power(condition: &ir::Condition) -> Option<i64> {
    use ir::ObjectFilter as Filter;
    let Some((ir::PlayerRef::DefendingPlayerOf(object), Filter::AllOf(filters), 1)) =
        control_count(condition)
    else {
        return None;
    };
    if !matches!(object.as_ref(), ir::ObjectRef::Source) || filters.len() != 3 {
        return None;
    }
    let creature = |filter: &Filter| matches!(filter, Filter::CardType(CardType::Creature));
    let untapped = |filter: &Filter| matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::Tapped));
    if filters.iter().filter(|filter| creature(filter)).count() != 1
        || filters.iter().filter(|filter| untapped(filter)).count() != 1
    {
        return None;
    }
    power_at_least(
        filters
            .iter()
            .find(|filter| !creature(filter) && !untapped(filter))?,
    )
}

fn companion_role(change: &ir::Change) -> Option<&ir::CombatRole> {
    // A participating source contributes one to its own declaration, so a
    // total greater than one requires one other attacker or blocker.
    let ir::Change::Rule(ir::RuleChange::CombatGroup {
        role,
        participants: ir::ObjectFilter::Any,
        others_only: false,
        comparison: ir::Comparison::Greater,
        amount: ir::Expr::Constant(1),
    }) = change
    else {
        return None;
    };
    Some(role)
}

fn participation(change: &ir::Change) -> Option<(CombatParticipationRole, u16)> {
    match companion_role(change) {
        Some(ir::CombatRole::Attacker) => return Some((CombatParticipationRole::Attacker, 1)),
        Some(ir::CombatRole::Blocker) => return Some((CombatParticipationRole::Blocker, 1)),
        Some(ir::CombatRole::BlockedAttacker) | None => {}
    }
    let ir::Change::Rule(ir::RuleChange::CombatGroup {
        role,
        participants: ir::ObjectFilter::CardType(CardType::Creature),
        others_only: true,
        comparison: ir::Comparison::GreaterOrEqual,
        amount: ir::Expr::Constant(minimum),
    }) = change
    else {
        return None;
    };
    let role = match role {
        ir::CombatRole::Attacker => CombatParticipationRole::Attacker,
        ir::CombatRole::Blocker => CombatParticipationRole::Blocker,
        ir::CombatRole::BlockedAttacker => return None,
    };
    Some((role, positive(*minimum)?))
}

pub(super) fn attached(host: aura::Host, changes: &[ir::Change]) -> Option<Lowered> {
    if let Some(lowered) = attached_attack_exception(host, changes) {
        return Some(lowered);
    }
    if !host.creature() {
        return None;
    }
    let selector = crate::compiler_static::attached_selector(PermanentType::Creature);
    match changes {
        [
            ir::Change::Rule(ir::RuleChange::RequireCombat {
                action: ir::ObjectAction::Attack(ir::AttackDefenders::Any),
                amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
            }),
        ] => Some(crate::compiler_static::require_attached_attack()),
        [ir::Change::Rule(ir::RuleChange::BlockCapacity(ir::BlockCapacity::Unlimited))] => Some((
            static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                selector,
                effects: vec![StaticPermanentEffect::CanBlockAnyNumber],
            }),
            "static.selected_permanent_effects",
            "continuous.selected_permanent_effects",
        )),
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
            ir::Change::Rule(ir::RuleChange::CombatGroup {
                role: ir::CombatRole::Attacker,
                participants: ir::ObjectFilter::Any,
                others_only: false,
                comparison: ir::Comparison::Equal,
                amount: ir::Expr::Constant(1),
            }),
        ] => Some(
            crate::compiler_static::attached_characteristics::fixed_characteristics(
                selector,
                Some((*power, *toughness)),
                Vec::new(),
                Some(StaticPermanentEffect::RestrictAttackersToAlone),
            ),
        ),
        _ => attached_qualification(&selector, changes)
            .or_else(|| attached_combat_payment(selector, changes)),
    }
}

fn attached_attack_exception(host: aura::Host, changes: &[ir::Change]) -> Option<Lowered> {
    use super::qualified_aura_host::QualifiedHost;
    use ir::{AttackCheck, AttackDefenders, Change, RuleChange};
    let [
        Change::Rule(RuleChange::AttackException {
            defenders: AttackDefenders::Any,
            ignore,
        }),
    ] = changes
    else {
        return None;
    };
    let mut selector = crate::compiler_static::attached_selector(PermanentType::Creature);
    let (effect, syntax, mechanic) = match (ignore, host) {
        (AttackCheck::Defender, aura::Host::Qualified(QualifiedHost::Subtype(subtype)))
            if crate::compiler_aura::is_subtype_name(subtype) =>
        {
            selector.subtypes.push(subtype.to_owned());
            (
                EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn {
                    selector: Some(selector),
                },
                "static.attached_can_attack_as_though_no_defender",
                "combat.ignore_defender_for_attack",
            )
        }
        (AttackCheck::SummoningSickness, host) if host.creature() => (
            EffectSpec::StaticAttachedCanAttackAsThoughHaste {
                selector,
                unless_entered_this_turn: false,
            },
            "static.attached_can_attack_as_though_haste",
            "combat.ignore_summoning_sickness_for_attack",
        ),
        _ => return None,
    };
    Some((static_effect_ast(effect), syntax, mechanic))
}

fn attached_qualification(
    selector: &crate::StaticPermanentSelector,
    changes: &[ir::Change],
) -> Option<Lowered> {
    use ir::{Change, Expr::Constant, ObjectAction, ObjectFilter as Filter, RuleChange};
    let (effects, syntax, mechanic) = match changes {
        [Change::Rule(RuleChange::Prohibit(ObjectAction::Block(Filter::Not(allowed))))]
            if only_flying_creatures(allowed) =>
        {
            return Some(
                crate::compiler_static_attached_aura::attached_flying_only_blocker(
                    selector.clone(),
                ),
            );
        }
        [Change::Rule(RuleChange::Prohibit(ObjectAction::Attack(ir::AttackDefenders::Any)))] => (
            vec![StaticPermanentEffect::RestrictAttacking],
            "static.attached_attack_prohibition",
            "combat.attached_attack_prohibition",
        ),
        [Change::Rule(RuleChange::Prohibit(ObjectAction::Activate(ir::ActivationFilter::Any)))] => {
            (
                vec![StaticPermanentEffect::RestrictActivatedAbilities],
                "static.attached_activated_ability_restriction",
                "continuous.attached_permanent_restriction",
            )
        }
        [Change::Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(Filter::Not(allowed))))]
            if matches!(allowed.as_ref(), Filter::Subtype(SubType::Wall)) =>
        {
            return Some((
                static_effect_ast(EffectSpec::StaticAttachedBlockableOnlyByWalls {
                    selector: selector.clone(),
                }),
                "static.attached_blockable_only_by_walls",
                "combat.blocker_subtype_restriction",
            ));
        }
        [Change::Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(Filter::Not(allowed))))]
            if let Filter::AnyOf(filters) = allowed.as_ref()
                && let [types, colored] = filters.as_slice()
                && matches!(
                    with_creature_type(types),
                    Some(Filter::CardType(CardType::Artifact))
                )
                && let Some(Filter::Color(color)) = with_creature_type(colored) =>
        {
            (
                vec![
                    StaticPermanentEffect::RestrictBlockersByPermanentTypesOrColor {
                        permanent_types: vec![PermanentType::Artifact, PermanentType::Creature],
                        color: super::color(color)?,
                    },
                ],
                "static.attached_blockable_only_by_artifact_or_white",
                "combat.blocker_qualification",
            )
        }
        [Change::Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(filter)))] => {
            let qualifier = with_creature_type(filter)?;
            if let Filter::Color(color) = qualifier {
                (
                    vec![StaticPermanentEffect::RestrictBlockersByColor(
                        super::color(color)?,
                    )],
                    "static.cant_be_blocked_by_color",
                    "combat.blocker_color_prohibition",
                )
            } else if matches!(qualifier, Filter::CardType(CardType::Artifact)) {
                (
                    vec![StaticPermanentEffect::RestrictBlockersByPermanentTypes(
                        vec![PermanentType::Artifact, PermanentType::Creature],
                    )],
                    "static.cant_be_blocked_by_permanent_types",
                    "combat.blocker_card_type_prohibition",
                )
            } else {
                (
                    vec![StaticPermanentEffect::RestrictBlockersByPowerAtLeast {
                        minimum_power: power_at_least(qualifier)?,
                    }],
                    "static.attached_cant_be_blocked_by_blocker_power_at_least",
                    "combat.blocker_power_prohibition",
                )
            }
        }
        [Change::Rule(RuleChange::Prohibit(ObjectAction::BeTargeted(Filter::AllOf(filters))))] => {
            let [Filter::AbilityOf(source), Filter::Not(excluded)] = filters.as_slice() else {
                return None;
            };
            let Filter::CardType(kind) = source.as_ref() else {
                return None;
            };
            if !matches!(excluded.as_ref(), Filter::OnStack(ir::StackTrait::Spell)) {
                return None;
            }
            (
                vec![StaticPermanentEffect::RestrictTargetingByPermanentTypes {
                    origin: crate::StaticTargetingOrigin::Ability,
                    permanent_types: vec![super::target_move::permanent_type(kind)?],
                }],
                "static.cant_be_targeted_by_permanent_types",
                "targeting.source_card_type_prohibition",
            )
        }
        [
            Change::Pump {
                power: Constant(power),
                toughness: Constant(toughness),
            },
            Change::Rule(RuleChange::Prohibit(ObjectAction::BeTargeted(Filter::OnStack(
                ir::StackTrait::Spell,
            )))),
        ] => (
            vec![
                StaticPermanentEffect::ModifyPowerToughness {
                    power: *power,
                    toughness: *toughness,
                },
                StaticPermanentEffect::RestrictTargetingByPermanentTypes {
                    origin: crate::StaticTargetingOrigin::Spell,
                    permanent_types: Vec::new(),
                },
            ],
            "static.attached_power_toughness_and_spell_prohibition",
            "continuous.attached_characteristics_and_targeting",
        ),
        _ => return None,
    };
    Some((
        static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: selector.clone(),
            effects,
        }),
        syntax,
        mechanic,
    ))
}

pub(super) fn coalesced_attached(host: aura::Host, changes: &[ir::Change]) -> Option<Vec<Lowered>> {
    use ir::{Change, ObjectAction, ObjectFilter as Filter, RuleChange};
    let [
        first @ Change::GrantKeyword(ir::Keyword::Flying),
        restriction @ Change::Rule(RuleChange::Prohibit(ObjectAction::Block(Filter::Not(allowed)))),
    ] = changes
    else {
        return None;
    };
    if !host.creature() || !only_flying_creatures(allowed) {
        return None;
    }
    Some(vec![
        host.continuous(std::slice::from_ref(first))?,
        attached(host, std::slice::from_ref(restriction))?,
    ])
}
fn attached_combat_payment(
    selector: crate::StaticPermanentSelector,
    changes: &[ir::Change],
) -> Option<Lowered> {
    use ir::{Change::Rule, ObjectAction, RuleChange};
    let effects = match changes {
        [
            Rule(RuleChange::CombatCost {
                action: ObjectAction::Attack(ir::AttackDefenders::Any),
                payer: ir::PlayerRef::DeclaringPlayer,
                cost,
            }),
        ] => vec![StaticPermanentEffect::RestrictAttackUnlessControllerPays {
            generic_cost: generic_payment(cost)?,
        }],
        [
            Rule(RuleChange::CombatCost {
                action: ObjectAction::Block(ir::ObjectFilter::Any),
                payer: ir::PlayerRef::DeclaringPlayer,
                cost,
            }),
        ] => vec![StaticPermanentEffect::RestrictBlockUnlessControllerPays {
            generic_cost: generic_payment(cost)?,
        }],
        [
            Rule(RuleChange::CombatCost {
                action: ObjectAction::Attack(ir::AttackDefenders::Any),
                payer: ir::PlayerRef::DeclaringPlayer,
                cost: attack,
            }),
            Rule(RuleChange::CombatCost {
                action: ObjectAction::Block(ir::ObjectFilter::Any),
                payer: ir::PlayerRef::DeclaringPlayer,
                cost: block,
            }),
        ] => vec![
            StaticPermanentEffect::RestrictAttackUnlessControllerPays {
                generic_cost: generic_payment(attack)?,
            },
            StaticPermanentEffect::RestrictBlockUnlessControllerPays {
                generic_cost: generic_payment(block)?,
            },
        ],
        _ => return None,
    };
    Some((
        static_effect_ast(EffectSpec::StaticSelectedPermanentEffects { selector, effects }),
        "static.attached_attack_payment",
        "combat.attack_payment",
    ))
}

pub(super) fn battlefield(
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{Change::Rule, CostPart, ObjectAction, ObjectFilter, RuleChange};
    if matches!(
        changes,
        [Rule(RuleChange::Prohibit(ObjectAction::Attack(
            ir::AttackDefenders::Any
        )))]
    ) && objects
        .battlefield_filter()
        .is_some_and(super::activation::controlled_creatures)
    {
        return Some((
            crate::compiler_static_selected::controller_creatures_cant_attack_ast(),
            "static.cant_attack",
            "combat.controller_attack_prohibition",
        ));
    }
    if let Some(lowered) =
        relative_power(objects, changes).or_else(|| historical_blocking_or_attack(objects, changes))
    {
        return Some(lowered);
    }
    if aura_host.is_some_and(aura::Host::creature)
        && let Some(lowered) = attack_attached_controller(objects, changes)
    {
        return Some(lowered);
    }
    let [
        Rule(RuleChange::CombatCost {
            action: ObjectAction::Attack(ir::AttackDefenders::Any),
            payer: ir::PlayerRef::DeclaringPlayer,
            cost,
        }),
    ] = changes
    else {
        return None;
    };
    let [
        CostPart::Sacrifice {
            objects:
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter: ObjectFilter::CardType(CardType::Land),
                },
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        filter: ObjectFilter::AllOf(filters),
        ..
    } = objects
    else {
        return None;
    };
    if !matches!(
        filters.as_slice(),
        [
            ObjectFilter::Color(_),
            ObjectFilter::CardType(CardType::Creature)
        ] | [
            ObjectFilter::CardType(CardType::Creature),
            ObjectFilter::Color(_)
        ]
    ) {
        return None;
    }
    let selector = permanents::battlefield_selector(objects)?;
    if matches!(selector.color, None | Some(crate::ManaColor::Colorless)) {
        return None;
    }
    Some((
        static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: vec![StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesLand],
        }),
        "static.selected_permanent_effects",
        "continuous.selected_permanent_effects",
    ))
}

fn historical_blocking_or_attack(
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Option<Lowered> {
    use ir::{Change, ObjectAction, ObjectFilter as Filter, RuleChange};
    let qualifier = with_creature_type(objects.battlefield_filter()?)?;
    let [Change::Rule(rule)] = changes else {
        return None;
    };
    match (qualifier, rule) {
        (
            Filter::HasKeywordFamily(ir::KeywordFamily::Landwalk),
            RuleChange::BlockedAsThoughLacking(operand),
        ) if matches!(operand.as_ref(), ir::Operand::Term { family, form, operands }
            if family == "CheckHasable" && form == "AnyLandwalk" && operands.is_empty()) =>
        {
            Some((
                static_effect_ast(EffectSpec::LandwalkDoesNotApply),
                "static.landwalk_does_not_apply",
                "combat.landwalk_does_not_apply",
            ))
        }
        (
            Filter::History {
                event: ir::ObjectHistory::Attacked,
                window: ir::ObjectWindow::LastTurnOf(ir::PlayerRef::ControllerOf(object)),
            },
            RuleChange::Prohibit(ObjectAction::Attack(ir::AttackDefenders::Any)),
        ) if matches!(object.as_ref(), ir::ObjectRef::Candidate) => Some((
            static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                selector: crate::compiler_static_selected::global_creature_selector(),
                effects: vec![
                    StaticPermanentEffect::RestrictAttackIfAttackedDuringControllersLastTurn,
                ],
            }),
            "static.global_last_turn_attack_restriction",
            "combat.last_turn_attack_restriction",
        )),
        _ => None,
    }
}

fn attack_attached_controller(objects: &ir::ObjectSet, changes: &[ir::Change]) -> Option<Lowered> {
    use ir::{
        AttackDefenders, Change, Expr, ObjectAction, ObjectFilter, ObjectRef, PlayerRef, PlayerSet,
        RuleChange,
    };
    if !matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ObjectFilter::CardType(CardType::Creature),
        }
    ) {
        return None;
    }
    let [
        Change::Rule(RuleChange::RequireCombat {
            action:
                ObjectAction::Attack(AttackDefenders::Players(PlayerSet::One(PlayerRef::ControllerOf(
                    host,
                )))),
            amount: ir::RequirementAmount::AtLeast(Expr::Constant(1)),
        }),
    ] = changes
    else {
        return None;
    };
    matches!(host.as_ref(), ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source))
        .then(|| crate::compiler_static::attached_controller_attack_requirement::attack_attached_controller(
            crate::compiler_static_selected::global_creature_selector(),
        ))
}

fn relative_power(objects: &ir::ObjectSet, changes: &[ir::Change]) -> Option<Lowered> {
    let ir::ObjectSet::Zone {
        filter,
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
    } = objects
    else {
        return None;
    };
    let [
        ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::Block(
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        ))),
    ] = changes
    else {
        return None;
    };
    if !matches!(
        with_creature_type(filter)?,
        ir::ObjectFilter::Property {
            property: ir::Property::Power,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Less,
                value: ir::Expr::ObjectProperty {
                    object: ir::ObjectRef::Source,
                    property: ir::Property::Power,
                    information: ir::Information::CurrentOrLastKnown
                }
            },
        }
    ) {
        return None;
    }
    Some((
        static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::CantBeBlockedByLowerPower,
        )),
        "static.cant_be_blocked_by_lower_power",
        "combat.relative_power_prohibition",
    ))
}

fn generic_payment(cost: &ir::Cost) -> Option<u32> {
    let [ir::CostPart::Mana(mana)] = cost.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Generic(amount)] = mana.as_slice() else {
        return None;
    };
    (*amount > 0).then_some(*amount)
}

fn positive(count: i64) -> Option<u16> {
    u16::try_from(count).ok().filter(|count| *count > 0)
}
