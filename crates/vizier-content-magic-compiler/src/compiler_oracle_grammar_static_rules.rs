//! Static rules with explicit selectors and player bindings.

#[path = "compiler_oracle_grammar_entry_permanent_threshold.rs"]
mod permanent_threshold;

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{
    EffectSpec, GrantedKeyword, PermanentType, SourceTapCondition, UntapRestrictionSubject,
};

use super::super::keywords::granted_flag;
use super::{
    Lowered, color, mechanics::land_label, single_operation, target_move, without_presentation,
};

pub(in crate::compiler::oracle_grammar) fn source_entry_and_untap(
    entry: &ir::Ability,
    untap: &ir::Ability,
) -> bool {
    use ir::{Ability, ObjectFilter, ObjectRef::Source};
    let Ability::Replacement {
        active: ir::ReplacementActive::SourceEntering,
        event:
            ir::ReplacementEvent::Enter {
                objects: ObjectFilter::SameObject(Source),
            },
        body,
    } = without_presentation(entry)
    else {
        return false;
    };
    let Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(Source)),
        changes,
    } = without_presentation(untap)
    else {
        return false;
    };
    sets_tapped(body)
        && matches!(changes.as_slice(), [ir::Change::Rule(rule)]
            if matches!(on_affected_controllers_untap(rule), Some(ir::UntapBehavior::Skip)))
}

pub(in crate::compiler::oracle_grammar) fn colorless_damage_sources(
    abilities: &[ir::Ability],
    clause: Option<&str>,
) -> Option<Lowered> {
    use ir::{
        Ability, Change, EffectSubjects, ObjectFilter, ObjectKind, ObjectSet, RuleChange, ZoneScope,
    };

    fn mask(filter: &ObjectFilter) -> Option<u8> {
        match filter {
            ObjectFilter::Color(value) => Some(color(value)?.runtime_bit()),
            ObjectFilter::AnyOf(filters) if !filters.is_empty() => filters
                .iter()
                .try_fold(0, |bits, filter| Some(bits | mask(filter)?)),
            _ => None,
        }
    }

    // Both selectors must come from the same printed ability.
    clause?
        .ends_with(" permanents and spells are colorless sources of damage.")
        .then_some(())?;
    let Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: EffectSubjects::Objects(objects),
        changes,
    } = without_presentation(abilities.first()?)
    else {
        return None;
    };
    if !matches!(changes.as_slice(), [Change::Rule(RuleChange::Unique(rule))]
        if matches!(rule, ir::UniqueObjectRule::ColorlessSourceOfDamage))
    {
        return None;
    }
    let permanent_colors = objects.battlefield_filter()?;
    let Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected:
            EffectSubjects::Objects(ObjectSet::Zone {
                scope: ZoneScope::Shared(ir::EventZone::Stack),
                kind: ObjectKind::Spell,
                filter: spell_colors,
            }),
        changes,
    } = without_presentation(abilities.get(1)?)
    else {
        return None;
    };
    if !matches!(changes.as_slice(), [Change::ColorlessDamageSource]) {
        return None;
    }
    let colors = mask(permanent_colors)?;
    (colors != 0 && mask(spell_colors)? == colors).then(|| {
        crate::compiler_static_damage::interception(EffectSpec::StaticDamageInterception {
            source: crate::StaticDamageSource::Any,
            recipient: crate::StaticDamageRecipient::Controller,
            condition: crate::StaticDamageCondition::Always,
            outcome: crate::StaticDamageOutcome::ColorlessSourceForColors { mask: colors },
        })
    })
}

pub(super) fn standalone(ability: &ir::Ability) -> Option<Lowered> {
    opening_hand(ability).or_else(|| battlefield_replacement(ability))
}

fn opening_hand(ability: &ir::Ability) -> Option<Lowered> {
    use ir::{Instruction, Operand, Operation, PlayerRef::AbilityController, PlayerSet::One};
    let ir::Ability::OpeningHand { announcement, body } = without_presentation(ability) else {
        return None;
    };
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let Operation::BeginOnBattlefield {
        actor: One(AbilityController),
        flags,
    } = single_operation(body)?
    else {
        return None;
    };
    let Operand::List(flags) = flags.as_ref() else {
        return None;
    };
    (super::unannounced(announcement)
        && matches!(flags.as_slice(), [Operand::Term { family, form, operands }]
            if family == "EnterFlag" && form == "EntersNormally" && operands.is_empty()))
    .then(crate::compiler_opening_battlefield::begin_game_on_battlefield)
}

fn battlefield_replacement(ability: &ir::Ability) -> Option<Lowered> {
    use ir::{EventChange, Expr, Operation, PlayerRef::AbilityController, PlayerSet::One};
    let ir::Ability::Replacement {
        active: ir::ReplacementActive::Battlefield,
        event,
        body,
    } = without_presentation(ability)
    else {
        return None;
    };
    match event {
        ir::ReplacementEvent::Discard {
            players: One(AbilityController),
            causes: None,
            card: None,
            effect_only: true,
        } => {
            let [
                ir::Instruction::Optional {
                    decider: AbilityController,
                    body,
                },
            ] = body.instructions.as_slice()
            else {
                return None;
            };
            matches!(
                single_operation(body),
                Some(Operation::ModifyEvent {
                    change: EventChange::SetDestination(ir::Destination::OwnersLibraryTop),
                })
            )
            .then(crate::compiler_static_replacement::effect_discard_may_topdeck)
        }
        ir::ReplacementEvent::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects,
        } if matches!(
            single_operation(body)?,
            Operation::ModifyEvent {
                change: EventChange::SetDestination(ir::Destination::OwnersHand),
            }
        ) =>
        {
            let mut expected = crate::compiler_static_power_toughness::creature_selector(None);
            expected.controller = crate::StaticControllerScope::SourceController;
            expected.object_relation = crate::StaticObjectRelation::EnchantedByAnyAura;
            (super::permanents::permanent_selector(objects)? == expected).then_some((
                crate::ability_spec::static_effect_ast(EffectSpec::ReplacementEffect(
                    crate::ReplacementEffectSpec::EnchantedCreatureWouldDieReturnToHand,
                )),
                "replacement.enchanted_creature_you_control_returns_to_owner_hand",
                "zone.enchanted_creature_returns_to_owner_hand",
            ))
        }
        ir::ReplacementEvent::Player {
            event: ir::ReplacedPlayerEvent::GainLife,
            players: One(AbilityController),
        } => {
            let [
                ir::Instruction::Effect {
                    operation:
                        Operation::ModifyEvent {
                            change: EventChange::Cancel,
                        },
                    ..
                },
                ir::Instruction::Effect {
                    operation:
                        Operation::GainLife {
                            players: One(AbilityController),
                            amount: Expr::Add(left, right),
                        },
                    ..
                },
            ] = body.instructions.as_slice()
            else {
                return None;
            };
            let ((Expr::EventAmount, Expr::Constant(amount))
            | (Expr::Constant(amount), Expr::EventAmount)) = (left.as_ref(), right.as_ref())
            else {
                return None;
            };
            Some(crate::compiler_static_replacement::increase_life_gain(
                u32::try_from(*amount).ok()?,
            ))
        }
        ir::ReplacementEvent::ProduceMana {
            by: None,
            sources: ir::ObjectFilter::CardType(CardType::Land),
        } => {
            // ReplaceMana applies once per unit. A constant one preserves the total produced.
            let Operation::ModifyEvent {
                change:
                    EventChange::ReplaceMana {
                        units: ir::ManaUnitFilter::All,
                        replacement:
                            ir::ManaUnitReplacement::Production(ir::ManaProduction::Amount {
                                color,
                                amount: Expr::Constant(1),
                            }),
                    },
            } = single_operation(body)?
            else {
                return None;
            };
            Some(
                crate::compiler_static::card_packet::land_mana_production_replacement(
                    super::player_rules::mana_kind(color)?,
                ),
            )
        }
        ir::ReplacementEvent::ProduceMana {
            by: None,
            sources: ir::ObjectFilter::Any,
        } => {
            let Operation::ModifyEvent {
                change: EventChange::ReplaceManaChoices(options),
            } = single_operation(body)?
            else {
                return None;
            };
            let mut seen = std::collections::BTreeSet::new();
            let replacements = options
                .iter()
                .map(|option| {
                    let ir::ObjectFilter::Subtype(subtype) = &option.sources else {
                        return None;
                    };
                    let name = super::mechanics::basic_land_label(subtype)?;
                    let land = crate::compiler_clause_parts::basic_land_subtype(name)?;
                    seen.insert(name).then_some((land, color(&option.color)?))
                })
                .collect::<Option<Vec<_>>>()?;
            (!replacements.is_empty())
                .then(|| crate::compiler_static::ice::basic_land_mana_replacement(replacements))
        }
        _ => None,
    }
}

pub(super) fn source_enters(body: &ir::Program) -> Option<Lowered> {
    source_enters_tapped(body)
        .or_else(|| super::entry_copy::ordinary(body))
        .or_else(|| source_enters_initialize_day(body))
}

fn source_enters_initialize_day(body: &ir::Program) -> Option<Lowered> {
    let [
        ir::Instruction::If {
            condition: ir::Condition::ItsNeitherDayNorNight,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (otherwise.instructions.is_empty()
        && matches!(
            single_operation(then),
            Some(ir::Operation::Keyword {
                action: ir::KeywordAction::BecomeDay,
                actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            })
        ))
    .then(crate::compiler_day_entry::initialize_day)
}

fn source_enters_tapped(body: &ir::Program) -> Option<Lowered> {
    use ir::{Condition, Expr, NumberTest, PlayerNumber, PlayerRef, PlayerSet};
    if sets_tapped(body) {
        return Some(crate::compiler_static::enters_tapped(None));
    }
    if matches!(
        single_operation(body),
        Some(ir::Operation::ModifyEvent {
            change: ir::EventChange::Entry(ir::BattlefieldState::Prepared),
        })
    ) {
        return Some(crate::compiler_prepare::enters_prepared());
    }
    let [
        ir::Instruction::If {
            condition: Condition::Not(negated),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() || !sets_tapped(then) {
        return None;
    }
    if let Condition::Compare {
        left: Expr::CountPlayers(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
        test:
            NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(minimum),
            },
    } = negated.as_ref()
    {
        let minimum = u16::try_from(*minimum)
            .ok()
            .filter(|minimum| *minimum > 0)?;
        return Some(crate::compiler_static::enters_tapped_unless(Some(
            vizier_content_magic::EntryTapException::OpponentsAtLeast(minimum),
        )));
    }
    if let Some(lowered) = permanent_threshold::lower(negated) {
        return Some(lowered);
    }
    let Condition::ExistsPlayer {
        players: PlayerSet::All,
        binding,
        condition,
    } = negated.as_ref()
    else {
        return None;
    };
    let Condition::Compare {
        left:
            Expr::PlayerNumber {
                player: PlayerRef::Bound(player),
                number: PlayerNumber::Life,
            },
        test:
            NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: Expr::Constant(threshold),
            },
    } = condition.as_ref()
    else {
        return None;
    };
    (player.0 == binding.0).then(|| crate::compiler_static::enters_tapped(Some(*threshold)))
}

fn sets_tapped(body: &ir::Program) -> bool {
    matches!(
        single_operation(body),
        Some(ir::Operation::ModifyEvent {
            change: ir::EventChange::SetTapped(true),
        })
    )
}

pub(super) fn enter_replacement(objects: &ir::ObjectFilter, body: &ir::Program) -> Option<Lowered> {
    use crate::compiler_static_replacement::{permanents_enter_tapped, types_enter_tapped};
    use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet::OpponentsOf};
    if !sets_tapped(body) {
        return None;
    }
    if matches!(objects, Filter::Any) {
        return Some(permanents_enter_tapped());
    }
    let (filter, opponents_only) = match objects {
        Filter::AllOf(parts) => match parts.as_slice() {
            [Filter::ControlledBy(OpponentsOf(AbilityController)), types]
            | [types, Filter::ControlledBy(OpponentsOf(AbilityController))] => (types, true),
            _ => return None,
        },
        types => (types, false),
    };
    let filters = match filter {
        Filter::AnyOf(parts) => parts.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let mut types = filters
        .iter()
        .map(target_move::type_filter)
        .collect::<Option<Vec<_>>>()?;
    types.sort_unstable();
    types.dedup();
    types_enter_tapped(types, opponents_only)
}

pub(super) fn source(changes: &[ir::Change]) -> Option<Lowered> {
    use ir::{Change::Rule, ObjectAction, RuleChange};
    let [Rule(rule)] = changes else {
        return None;
    };
    match rule {
        RuleChange::Prohibit(ObjectAction::BeBlocked(filter)) => blocked(filter),
        RuleChange::Prohibit(ObjectAction::Attack(defenders)) => attack(defenders),
        RuleChange::Prohibit(ObjectAction::BeAttachedBy {
            attachments: ir::ObjectFilter::Subtype(SubType::Aura),
            keep_existing: false,
        }) => Some(crate::compiler_static_selected::source_cant_be_enchanted()),
        _ => match on_affected_controllers_untap(rule)? {
            ir::UntapBehavior::Skip => Some(untap_restriction(UntapRestrictionSubject::Source)),
            ir::UntapBehavior::Optional => Some((
                crate::ability_spec::static_effect_ast(EffectSpec::StaticOptionalSourceUntap),
                "static.may_choose_not_to_untap_source",
                "turn.optional_source_untap",
            )),
            ir::UntapBehavior::Additional => None,
        },
    }
}

pub(super) fn named_banding(ability: &ir::Ability, bearer: &str) -> Option<Lowered> {
    use ir::ObjectFilter::{CardType as TypeFilter, Name};

    let ir::Ability::Mechanic {
        mechanic: ir::Mechanic::BandsWithOthers,
        cost: None,
        amount: None,
        filter: Some(ir::ObjectFilter::AllOf(filters)),
    } = ability
    else {
        return None;
    };
    matches!(
        filters.as_slice(),
        [TypeFilter(CardType::Creature), Name(name)] | [Name(name), TypeFilter(CardType::Creature)]
            if name == bearer
    )
    .then(|| {
        (
            crate::compiler_banding::source_bands_with_other(),
            "static.source_grant_keyword",
            "continuous.static_power_toughness_keyword",
        )
    })
}

pub(super) fn source_colored_targeting(
    changes: &[ir::Change],
    clause: Option<&str>,
) -> Option<Lowered> {
    use ir::{Change::Rule, ObjectAction::BeTargeted, ObjectFilter as F, RuleChange::Prohibit};
    // The existing selector also encodes the printed source type.
    clause?
        .starts_with("This enchantment can't be the target of ")
        .then_some(())?;
    let [
        Rule(Prohibit(BeTargeted(F::AllOf(spells)))),
        Rule(Prohibit(BeTargeted(F::AllOf(abilities)))),
    ] = changes
    else {
        return None;
    };
    let [F::OnStack(ir::StackTrait::Spell), F::Color(spell_color)] = spells.as_slice() else {
        return None;
    };
    let [F::Not(nonspell), F::AbilityOf(ability_source)] = abilities.as_slice() else {
        return None;
    };
    let F::Color(source_color) = ability_source.as_ref() else {
        return None;
    };
    if !matches!(nonspell.as_ref(), F::OnStack(ir::StackTrait::Spell)) {
        return None;
    }
    let spell_color = color(spell_color)?;
    (spell_color == color(source_color)?).then(|| {
        crate::compiler_static_targeting_color::source_color_restriction(
            crate::StaticTargetingOrigin::SpellOrAbility,
            spell_color,
        )
    })
}

fn blocked(filter: &ir::ObjectFilter) -> Option<Lowered> {
    use crate::ability_spec::BlockProhibition;
    use ir::ObjectFilter::{AllOf, Any, CardType as Type, HasKeyword, Subtype};
    let (effect, syntax, mechanic) = match filter {
        Any => (
            EffectSpec::StaticCantBeBlockedByWalls(BlockProhibition::All),
            "static.cant_be_blocked",
            "combat.block_prohibition",
        ),
        Subtype(SubType::Wall) => (
            EffectSpec::StaticCantBeBlockedByWalls(BlockProhibition::Walls),
            "static.cant_be_blocked_by_walls",
            "combat.blocker_subtype_prohibition",
        ),
        AllOf(filters) => match filters.as_slice() {
            [Type(CardType::Creature), HasKeyword(keyword)]
            | [HasKeyword(keyword), Type(CardType::Creature)] => (
                EffectSpec::StaticCantBeBlockedByPermanentTypes {
                    restriction: crate::BlockerRestrictionSpec::Keyword(granted_flag(keyword)?),
                },
                "static.cant_be_blocked_by_keyword",
                "combat.blocker_keyword_prohibition",
            ),
            [Type(CardType::Artifact), Type(CardType::Creature)]
            | [Type(CardType::Creature), Type(CardType::Artifact)] => (
                EffectSpec::StaticCantBeBlockedByPermanentTypes {
                    restriction: crate::BlockerRestrictionSpec::PermanentTypes(vec![
                        PermanentType::Artifact,
                        PermanentType::Creature,
                    ]),
                },
                "static.cant_be_blocked_by_permanent_types",
                "combat.blocker_card_type_prohibition",
            ),
            [Type(CardType::Creature), qualified] | [qualified, Type(CardType::Creature)] => {
                use crate::StaticRuleEffect::{
                    CantBeBlockedByBlockerPowerAtLeast as AtLeast,
                    CantBeBlockedByBlockerPowerAtMost as AtMost,
                };
                let (comparison, power) = power_comparison(qualified)?;
                let (restriction, syntax) = match comparison {
                    ir::Comparison::GreaterOrEqual => (
                        AtLeast(power),
                        "static.cant_be_blocked_by_blocker_power_at_least",
                    ),
                    ir::Comparison::LessOrEqual => (
                        AtMost(power),
                        "static.cant_be_blocked_by_blocker_power_at_most",
                    ),
                    _ => return None,
                };
                (
                    EffectSpec::StaticEffectDiscardMayTopdeck(restriction),
                    syntax,
                    "combat.blocker_power_prohibition",
                )
            }
            _ => return None,
        },
        _ => return None,
    };
    Some((
        crate::ability_spec::static_effect_ast(effect),
        syntax,
        mechanic,
    ))
}

fn attack(defenders: &ir::AttackDefenders) -> Option<Lowered> {
    let ir::AttackDefenders::DefendingPlayers(ir::PlayerSet::Matching { binding, condition }) =
        defenders
    else {
        return None;
    };
    let ir::Condition::Not(condition) = condition.as_ref() else {
        return None;
    };
    let Some((ir::PlayerRef::Bound(player), ir::ObjectFilter::Subtype(subtype), 1)) =
        control_count(condition.as_ref())
    else {
        return None;
    };
    if player.0 != binding.0 {
        return None;
    }
    let land = crate::compiler_clause_parts::basic_land_subtype(land_label(subtype)?)?;
    Some((
        crate::ability_spec::static_effect_ast(
            EffectSpec::StaticAttackUnlessDefenderControlsBasicLand(land),
        ),
        "static.attack_unless_defender_controls_basic_land",
        "combat.attack_basic_land_requirement",
    ))
}

pub(super) fn battlefield(objects: &ir::ObjectSet, changes: &[ir::Change]) -> Option<Lowered> {
    use ir::ObjectFilter as Filter;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    let [ir::Change::Rule(rule)] = changes else {
        return None;
    };
    if !matches!(
        on_affected_controllers_untap(rule)?,
        ir::UntapBehavior::Skip
    ) {
        return None;
    }
    let selector = match filter {
        Filter::Subtype(subtype) => UntapRestrictionSubject::PermanentTypeAndBasicLandType {
            permanent_type: PermanentType::Land,
            land_type: crate::compiler_clause_parts::basic_land_subtype(land_label(subtype)?)?,
        },
        Filter::AllOf(filters) => {
            let ([Filter::CardType(CardType::Creature), qualified]
            | [qualified, Filter::CardType(CardType::Creature)]) = filters.as_slice()
            else {
                return None;
            };
            match qualified {
                Filter::Color(kind) if !matches!(kind, ir::ManaColor::Colorless) => {
                    UntapRestrictionSubject::PermanentTypeAndColor {
                        permanent_type: PermanentType::Creature,
                        color: color(kind)?,
                    }
                }
                Filter::HasKeyword(keyword)
                    if granted_flag(keyword) == Some(GrantedKeyword::Flying) =>
                {
                    UntapRestrictionSubject::PermanentTypeAndKeyword {
                        permanent_type: PermanentType::Creature,
                        keyword: GrantedKeyword::Flying,
                    }
                }
                Filter::Not(excluded)
                    if matches!(excluded.as_ref(), Filter::HasKeyword(keyword)
                    if granted_flag(keyword) == Some(GrantedKeyword::Flying)) =>
                {
                    UntapRestrictionSubject::CreatureWithoutKeyword {
                        keyword: GrantedKeyword::Flying,
                    }
                }
                qualified => UntapRestrictionSubject::CreaturePowerAtLeast {
                    minimum_power: power_at_least(qualified)?,
                },
            }
        }
        _ => return None,
    };
    Some(untap_restriction(selector))
}

pub(super) fn power_at_least(filter: &ir::ObjectFilter) -> Option<i64> {
    let (comparison, power) = power_comparison(filter)?;
    matches!(comparison, ir::Comparison::GreaterOrEqual).then_some(power)
}

fn power_comparison(filter: &ir::ObjectFilter) -> Option<(&ir::Comparison, i64)> {
    let ir::ObjectFilter::Property {
        property: ir::Property::Power,
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(power),
            },
    } = filter
    else {
        return None;
    };
    Some((comparison, *power))
}

fn on_affected_controllers_untap(rule: &ir::RuleChange) -> Option<&ir::UntapBehavior> {
    let ir::RuleChange::UntapStep {
        players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)),
        behavior,
    } = rule
    else {
        return None;
    };
    matches!(object.as_ref(), ir::ObjectRef::Affected).then_some(behavior)
}

fn untap_restriction(subject: UntapRestrictionSubject) -> Lowered {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticUntapRestriction(subject)),
        "static.does_not_untap_during_controller_untap_step",
        "turn.untap_restriction",
    )
}

pub(super) fn all_players(changes: &[ir::Change]) -> Option<Lowered> {
    if matches!(
        changes,
        [ir::Change::PlayerRule(ir::PlayerRule::Prohibit(
            ir::PlayerAction::PlayLand {
                from: None,
                filter: ir::ObjectFilter::Any
            }
        ))]
    ) {
        return Some((
            crate::ability_spec::static_effect_ast(EffectSpec::ForbidLandPlaying),
            "static.players_cant_play_lands",
            "restriction.land_play_prohibition",
        ));
    }
    if matches!(
        changes,
        [ir::Change::PlayerRule(ir::PlayerRule::Skip(
            ir::TurnSection::Untap
        ))]
    ) {
        return Some((
            crate::ability_spec::static_effect_ast(EffectSpec::StaticPlayersSkipUntapSteps),
            "static.players_skip_untap_steps",
            "turn.skip_untap_step",
        ));
    }
    untap_maximum(changes, SourceTapCondition::Any)
}

pub(super) fn scoped_players(
    ability: &ir::Ability,
    host: Option<super::aura::Host>,
) -> Option<Lowered> {
    use ir::{
        Change, ObjectFilter as Filter, ObjectRef, PlayerAction, PlayerRef, PlayerRule,
        PlayerSet::One,
    };
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Players(players),
        changes,
    } = without_presentation(ability)
    else {
        return None;
    };
    match (players, changes.as_slice()) {
        (One(PlayerRef::ControllerOf(object)), [Change::PlayerRule(PlayerRule::Prohibit(
            PlayerAction::CastSpell { from: None, filter: Filter::CardType(CardType::Creature) },
        ))]) if matches!(object.as_ref(), ObjectRef::AttachedTo(holder) if matches!(holder.as_ref(), ObjectRef::Source))
            && host.is_some_and(super::aura::Host::creature) => Some((
            crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                selector: crate::compiler_static::attached_creature_selector(Vec::new()),
                effects: vec![crate::StaticPermanentEffect::RestrictControllerSpellCastingByPermanentType(PermanentType::Creature)],
            }),
            "static.attached_controller_spell_casting_restriction",
            "casting.attached_controller_permanent_type_prohibition",
        )),
        (One(PlayerRef::AbilityController), [Change::PlayerRule(PlayerRule::SpellCost {
            spells: Filter::Any,
            modifier: ir::SpellCostModifier::Alternate { cost: ir::PlayCost::Alternate(ir::Operand::Cost(cost)), limit: None },
        })]) => {
            let [ir::CostPart::Keyword { action: ir::CostKeyword::CollectEvidence, amount: Some(ir::Expr::Constant(amount)) }] = cost.parts.as_slice() else { return None; };
            let threshold = super::spell_program::bounded_count(*amount)?;
            Some((
                crate::ability_spec::static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
                    crate::StaticRuleEffect::CollectEvidenceAlternativeCost(threshold),
                )),
                "static.collect_evidence_alternative_cost",
                "collect_evidence.alternative_cost",
            ))
        }
        _ => None,
    }
}

fn attack_as_though_haste_unless_entered(
    condition: &ir::Condition,
    abilities: &[ir::Ability],
) -> Option<Lowered> {
    use ir::{Condition, Expr, NumberTest, ObjectFilter, ObjectRef, ObjectSet};
    let Condition::Not(entered) = condition else {
        return None;
    };
    let Condition::ObjectMatches {
        object: ObjectRef::Source,
        filter: ObjectFilter::Condition(enter_history),
    } = entered.as_ref()
    else {
        return None;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = enter_history.as_ref()
    else {
        return None;
    };
    let [
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
            changes,
        },
    ] = abilities
    else {
        return None;
    };
    (matches!(
        event.as_ref(),
        ir::EventSpec::ZoneChange {
            objects: ObjectFilter::SameObject(ObjectRef::Candidate),
            from: None,
            to: ir::EventZone::Battlefield,
        }
    ) && matches!(
        changes.as_slice(),
        [ir::Change::Rule(ir::RuleChange::AttackException {
            ignore: ir::AttackCheck::SummoningSickness,
            defenders: ir::AttackDefenders::Any,
        })]
    ))
    .then(crate::compiler_static::haste::attack_as_though_haste_unless_entered_this_turn)
}

pub(super) fn conditional(
    condition: &ir::Condition,
    abilities: &[ir::Ability],
    source_type: Option<PermanentType>,
    clause: Option<&str>,
) -> Option<Lowered> {
    use ir::{
        Ability, Change, Condition, EffectSubjects, ObjectFilter, PlayerAction, PlayerRef,
        PlayerRule, PlayerSet, StaticKind,
    };
    if matches!(
        condition,
        Condition::PlayerIsActive(PlayerRef::AbilityController)
    ) && let [
        Ability::Static {
            kind: StaticKind::Ordinary,
            affected: EffectSubjects::Players(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
            changes,
        },
    ] = abilities
        && matches!(
            changes.as_slice(),
            [Change::PlayerRule(PlayerRule::Prohibit(
                PlayerAction::CastSpell {
                    from: None,
                    filter: ObjectFilter::Any
                }
            ))]
        )
    {
        return Some(crate::compiler_spell_prohibition::opponents_turn());
    }
    if source_type == Some(PermanentType::Creature)
        && let Some(lowered) = source_land_modifier(condition, abilities, clause)
    {
        return Some(lowered);
    }
    if let Some(lowered) = conditional_untap(condition, abilities) {
        return Some(lowered);
    }
    if source_type == Some(PermanentType::Creature)
        && let Some(lowered) = attack_as_though_haste_unless_entered(condition, abilities)
    {
        return Some(lowered);
    }
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
    else {
        return None;
    };
    let tap = match filter {
        ir::ObjectFilter::Tapped => SourceTapCondition::Tapped,
        ir::ObjectFilter::Not(filter) if matches!(filter.as_ref(), ir::ObjectFilter::Tapped) => {
            SourceTapCondition::Untapped
        }
        _ => return None,
    };
    let [
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Players(ir::PlayerSet::All),
            changes,
        },
    ] = abilities
    else {
        return None;
    };
    untap_maximum(changes, tap)
}

fn conditional_untap(condition: &ir::Condition, abilities: &[ir::Ability]) -> Option<Lowered> {
    use UntapRestrictionSubject as Subject;
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef};

    let [
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(affected)),
            changes,
        },
    ] = abilities
    else {
        return None;
    };
    let [ir::Change::Rule(rule)] = changes.as_slice() else {
        return None;
    };
    if !matches!(
        on_affected_controllers_untap(rule),
        Some(ir::UntapBehavior::Skip)
    ) {
        return None;
    }
    let ir::Condition::ObjectMatches { object, filter } = condition else {
        return None;
    };
    let subject = match (affected, object, filter) {
        (
            affected,
            ObjectRef::Source,
            Filter::Counters {
                comparison: ir::Comparison::Greater,
                kind: Some(counter),
                value: ir::Expr::Constant(0),
            },
        ) => {
            let counter = super::permanents::counter(counter)?;
            match affected {
                ObjectRef::Source => Subject::SourceIfCounter { counter },
                ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source) => {
                    Subject::AttachedObjectIfSourceCounter { counter }
                }
                _ => return None,
            }
        }
        (
            ObjectRef::Source,
            ObjectRef::Source,
            Filter::History {
                event: ir::ObjectHistory::Attacked,
                window: ir::ObjectWindow::LastTurnOf(PlayerRef::AbilityController),
            },
        ) => Subject::SourceIfAttackedDuringControllersLastTurn,
        (
            ObjectRef::AttachedTo(affected),
            ObjectRef::AttachedTo(observed),
            Filter::History {
                event: ir::ObjectHistory::Attacked,
                window: ir::ObjectWindow::LastTurnOf(PlayerRef::ControllerOf(candidate)),
            },
        ) if matches!(affected.as_ref(), ObjectRef::Source)
            && matches!(observed.as_ref(), ObjectRef::Source)
            && matches!(candidate.as_ref(), ObjectRef::Candidate) =>
        {
            Subject::AttachedObjectIfAttackedDuringControllersLastTurn
        }
        _ => return None,
    };
    Some(untap_restriction(subject))
}

fn source_land_modifier(
    condition: &ir::Condition,
    abilities: &[ir::Ability],
    clause: Option<&str>,
) -> Option<Lowered> {
    let Some((ir::PlayerRef::AbilityController, ir::ObjectFilter::Subtype(subtype), 1)) =
        control_count(condition)
    else {
        return None;
    };
    let subtype = land_label(subtype)?;
    let [
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            changes,
        },
    ] = abilities
    else {
        return None;
    };
    let (power, toughness, keyword) = match changes.as_slice() {
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
        ] => (*power, *toughness, None),
        [ir::Change::GrantKeyword(keyword)] => (0, 0, Some(granted_flag(keyword)?)),
        [ir::Change::GrantAbility(ability)]
            if super::attached_grants::is_unparameterized(ability, ir::Mechanic::Banding) =>
        {
            (0, 0, Some(crate::GrantedKeyword::Banding))
        }
        _ => return None,
    };
    let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
    selector.object_relation = crate::StaticObjectRelation::Source;
    let land = crate::ObjectSetSelector {
        region: vizier_rules::RegionKind::Battlefield,
        color_negated: false,
        region_owner: None,
        owner: None,
        controller: Some(crate::EffectRecipient::AbilityController),
        color: None,
        permanent_types: vec![PermanentType::Land],
        required_subtypes: vec![subtype.to_owned()],
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    };
    Some((
        crate::ability_spec::static_effect_ast(
            crate::compiler_permanent_condition::wrap_static_effect(
                EffectSpec::StaticPowerToughness {
                    power,
                    toughness,
                    selector,
                    keyword,
                },
                Some(crate::EffectCondition::ObjectSetNonEmpty(Box::new(land))),
            ),
        ),
        "static.conditional_permanent_set",
        if clause.is_some_and(|clause| clause.starts_with("As long as ")) {
            "continuous.conditional_static_modifier_leading"
        } else {
            "continuous.conditional_static_modifier"
        },
    ))
}

fn untap_maximum(changes: &[ir::Change], tap: SourceTapCondition) -> Option<Lowered> {
    let [
        ir::Change::PlayerRule(ir::PlayerRule::UntapLimit {
            permanents: ir::ObjectFilter::CardType(kind),
            amount: ir::Expr::Constant(1),
        }),
    ] = changes
    else {
        return None;
    };
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticUntapMaximum {
            permanent_type: target_move::permanent_type(kind)?,
            maximum: 1,
            source_tap_condition: tap,
        }),
        "static.untap_maximum",
        "turn.untap_maximum",
    ))
}
