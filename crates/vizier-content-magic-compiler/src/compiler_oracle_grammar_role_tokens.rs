//! Lower predefined Roles with typed attachment subjects and verified recipes.
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{
    AbilityAst, AbilityZone, EffectPrimitive, EffectRecipient, EffectSpec, PermanentType,
    TargetSpec, TargetSpecControllerRelation, TargetSpecPredicate,
};

use super::{
    Lowered, is_source_entry, single_operation, unannounced, zone_triggers::is_source_death,
};

#[path = "compiler_oracle_grammar_role_sequences.rs"]
mod sequences;
pub(super) use sequences::{activated_sequence, spell_sequence};

fn activated_role(
    activation: crate::ActivationSpec,
    target: TargetSpec,
    effects: Vec<EffectSpec>,
) -> Lowered {
    (
        crate::ability_spec::activated_effects(activation, vec![target], effects, None),
        "activated.create_attached_token",
        "object.create_attached_token",
    )
}

pub(super) fn trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    if let Some(lowered) = controlled_enchanted_draw(event, announcement, operation) {
        return Some(lowered);
    }
    let (effect, target) = token(announcement, operation)?;
    let (destination, syntax) = match (is_source_entry(event), is_source_death(event), &target) {
        (true, false, None) => (
            AbilityZone::Battlefield,
            "trigger.source_enters_create_attached_token",
        ),
        (false, true, Some(target)) if target.minimum == 0 => (
            AbilityZone::Graveyard,
            "trigger.source_dies_create_attached_token",
        ),
        _ => return targeted_trigger(event, target?, effect),
    };
    let from = (destination == AbilityZone::Graveyard).then_some(AbilityZone::Battlefield);
    let mut ast =
        crate::compiler_triggers::source_zone_change_effect_ast(from, Some(destination), effect);
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.extend(target);
    Some((ast, syntax, "object.create_attached_token"))
}

fn targeted_trigger(
    event: &ir::EventSpec,
    target: TargetSpec,
    effect: EffectSpec,
) -> Option<Lowered> {
    use ir::{EventSpec, ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    match event {
        EventSpec::AnyOf(events) if target.minimum == 1 => {
            let [first, second] = events.as_slice() else {
                return None;
            };
            let (entry, attack) = if is_source_entry(first) {
                (first, second)
            } else {
                (second, first)
            };
            if !is_source_entry(entry)
                || !matches!(
                    attack,
                    EventSpec::Object {
                        event: ir::ObjectEvent::Attacks,
                        objects: Filter::SameObject(ObjectRef::Source),
                    }
                )
            {
                return None;
            }
            crate::compiler_virtuous_role::entry_or_attack(target, effect)
        }
        EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: PlayerSet::One(PlayerRef::AbilityController),
            spells: Filter::AnyOf(types),
        } if target.minimum == 0
            && matches!(
                types.as_slice(),
                [
                    Filter::CardType(CardType::Instant),
                    Filter::CardType(CardType::Sorcery)
                ]
            ) =>
        {
            Some((
                crate::compiler_triggers::spell_cast::spell_cast_trigger_ast_with_targets(
                    TargetSpecPredicate::SpellCardTypes(vec!["Instant".into(), "Sorcery".into()]),
                    crate::TriggerControllerScope::SourceController,
                    None,
                    vec![target],
                    effect,
                ),
                "trigger.cast_attached_token",
                "object.create_attached_token",
            ))
        }
        _ => None,
    }
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let (effect, target) = token(announcement, operation)?;
    Some(activated_role(
        super::activation::fixed_activation(cost, limits)?,
        target?,
        vec![effect],
    ))
}

pub(super) fn spell(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<Lowered> {
    let (effect, target) = token(announcement, operation)?;
    Some((
        crate::ability_spec::spell_effects(vec![target?], vec![effect], None),
        "spell.create_attached_token",
        "object.create_attached_token",
    ))
}

pub(super) fn token(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<(EffectSpec, Option<TargetSpec>)> {
    use ir::ObjectRef;
    let (definition, attachment) = attached_role(operation)?;
    let (recipient, target) = match attachment {
        ObjectRef::Source if unannounced(announcement) => (EffectRecipient::Source, None),
        ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        } => (
            EffectRecipient::Target,
            Some(role_target(super::lone_target_slot(announcement)?)?),
        ),
        _ => return None,
    };
    Some((role_effect(definition, recipient)?, target))
}

pub(super) fn role_in_slot(
    operation: &ir::Operation,
    target: &ir::TargetSpec,
) -> Option<(EffectSpec, TargetSpec)> {
    let (definition, attachment) = attached_role(operation)?;
    if !matches!(attachment, ir::ObjectRef::Target { slot, index: 0 } if slot.0 == target.slot.0)
        || target.chooser.is_some()
        || target.distribute.is_some()
        || !target.constraints.is_empty()
    {
        return None;
    }
    Some((
        role_effect(definition, EffectRecipient::Target)?,
        role_target(target)?,
    ))
}

pub(super) fn role_for_bound_object(
    operation: &ir::Operation,
    binding: &ir::LoopBinding,
) -> Option<EffectSpec> {
    let (definition, attachment) = attached_role(operation)?;
    matches!(attachment, ir::ObjectRef::Bound(object) if object.0 == binding.0).then_some(())?;
    role_effect(definition, EffectRecipient::Target)
}

fn attached_role(operation: &ir::Operation) -> Option<(&ir::TokenDefinition, &ir::ObjectRef)> {
    use ir::{Expr::Constant, PlayerRef, PlayerSet};
    let ir::Operation::CreateTokens {
        players: PlayerSet::One(PlayerRef::AbilityController),
        tokens,
        entry:
            ir::BattlefieldArrival {
                controller: None,
                tapped: false,
                counters,
                states,
            },
    } = operation
    else {
        return None;
    };
    let [
        ir::TokenSpec {
            amount: Constant(1),
            words: ir::TokenWords::Rules,
            recipe: ir::TokenRecipe::Defined(definition),
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    let [ir::BattlefieldState::AttachedTo(attachment)] = states.as_slice() else {
        return None;
    };
    counters.is_empty().then_some((definition, attachment))
}

fn role_effect(definition: &ir::TokenDefinition, recipient: EffectRecipient) -> Option<EffectSpec> {
    let token = crate::compiler_role_token::role(role_name(definition)?)?;
    Some(EffectSpec::Primitive(
        EffectPrimitive::TokenCreationAttached {
            token,
            recipient,
            trigger: None,
        },
    ))
}

fn role_target(target: &ir::TargetSpec) -> Option<TargetSpec> {
    use ir::{Expr::Constant, ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    if target.players.is_some()
        || !super::target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let minimum = match target.count {
        ir::Count::Exactly(Constant(1)) => 1,
        ir::Count::UpTo(Constant(1)) => 0,
        _ => return None,
    };
    let filters = match &target.filter {
        Filter::AllOf(filters) => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let controlled = filters.iter().any(|f| {
        matches!(
            f,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    });
    let other = filters.iter().any(|f| matches!(f, Filter::Not(f) if matches!(f.as_ref(), Filter::SameObject(ObjectRef::Source))));
    if filters.len() != 1 + usize::from(controlled) + usize::from(other)
        || !filters
            .iter()
            .any(|f| matches!(f, Filter::CardType(CardType::Creature)))
    {
        return None;
    }
    let predicate = if other {
        let relation = if controlled {
            TargetSpecControllerRelation::SourceController
        } else {
            TargetSpecControllerRelation::Any
        };
        let mut predicate =
            crate::compiler_clause_parts::creature_characteristics(Vec::new(), relation);
        let TargetSpecPredicate::PermanentCharacteristics { exclude_source, .. } = &mut predicate
        else {
            return None;
        };
        *exclude_source = true;
        predicate
    } else if controlled {
        TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Creature])
    } else {
        super::creature_target()
    };
    let mut target = crate::ability_spec::one(predicate);
    target.minimum = minimum;
    Some(target)
}

fn role_name(definition: &ir::TokenDefinition) -> Option<&str> {
    use ir::{
        Ability, Change, EffectSubjects, Expr::Constant, ObjectFilter as Filter, ObjectRef,
        ObjectSet,
    };
    let ir::TokenDefinition {
        name: ir::TokenName::Explicit(name),
        colors,
        chosen_color: false,
        chosen_creature_type: false,
        supertypes,
        card_types,
        subtypes,
        power_toughness: None,
        abilities,
        abilities_of: None,
    } = definition
    else {
        return None;
    };
    if !colors.is_empty()
        || !supertypes.is_empty()
        || !matches!(card_types.as_slice(), [CardType::Enchantment])
        || !matches!(subtypes.as_slice(), [SubType::Aura, SubType::Role])
    {
        return None;
    }
    let [
        Ability::Enchant {
            hosts: ir::EnchantHosts::Permanents(Filter::CardType(CardType::Creature)),
        },
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::AttachedTo(source))),
            changes,
        },
        remaining @ ..,
    ] = abilities.as_slice()
    else {
        return None;
    };
    if !matches!(source.as_ref(), ObjectRef::Source) {
        return None;
    }
    let valid = match (name.as_str(), changes.as_slice(), remaining) {
        (
            "Cursed",
            [
                Change::SetBasePowerToughness {
                    power: Some(Constant(1)),
                    toughness: Some(Constant(1)),
                },
            ],
            [],
        )
        | (
            "Monster",
            [
                Change::Pump {
                    power: Constant(1),
                    toughness: Constant(1),
                },
                Change::GrantKeyword(ir::Keyword::Trample),
            ],
            [],
        ) => true,
        (
            "Sorcerer",
            [
                Change::Pump {
                    power: Constant(1),
                    toughness: Constant(1),
                },
                Change::GrantAbility(ability),
            ],
            [],
        ) => role_attack(ability, false),
        ("Young Hero", [Change::GrantAbility(ability)], []) => role_attack(ability, true),
        ("Virtuous", [Change::Pump { power, toughness }], []) => {
            controlled_enchantment_count(power) && controlled_enchantment_count(toughness)
        }
        (
            "Royal",
            [
                Change::Pump {
                    power: Constant(1),
                    toughness: Constant(1),
                },
                Change::GrantKeyword(ir::Keyword::Ward(cost)),
            ],
            [],
        ) => matches!(
            cost.parts.as_slice(),
            [ir::CostPart::Mana(symbols)] if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(1)])
        ),
        (
            "Wicked",
            [
                Change::Pump {
                    power: Constant(1),
                    toughness: Constant(1),
                },
            ],
            [
                Ability::Triggered {
                    event,
                    announcement,
                    intervening_if: None,
                    body,
                    limits,
                },
            ],
        ) => {
            is_source_death(event)
                && unannounced(announcement)
                && limits.per_turn.is_none()
                && limits.total.is_none()
                && matches!(
                    single_operation(body),
                    Some(ir::Operation::LoseLife {
                        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
                        amount: Constant(1)
                    })
                )
        }
        _ => false,
    };
    valid.then_some(name)
}

fn role_attack(ability: &ir::Ability, young_hero: bool) -> bool {
    use ir::{
        Condition, Expr::Constant, ObjectFilter as Filter, ObjectRef, ObjectSet, Operation,
        PlayerRef, PlayerSet,
    };
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Object {
                event: ir::ObjectEvent::Attacks,
                objects: Filter::SameObject(ObjectRef::Source),
            },
        intervening_if,
        announcement,
        body,
        limits: ir::TriggerLimits {
            total: None,
            per_turn: None,
        },
    } = ability
    else {
        return false;
    };
    if !unannounced(announcement) {
        return false;
    }
    match (young_hero, intervening_if, single_operation(body)) {
        (
            false,
            None,
            Some(Operation::Scry {
                players: PlayerSet::One(PlayerRef::AbilityController),
                amount: Constant(1),
            }),
        ) => true,
        (
            true,
            Some(Condition::ObjectMatches {
                object: ObjectRef::Source,
                filter:
                    Filter::Property {
                        property: ir::Property::Toughness,
                        test:
                            ir::NumberTest::Compare {
                                comparison: ir::Comparison::LessOrEqual,
                                value: Constant(3),
                            },
                    },
            }),
            Some(operation),
        ) => matches!(
            super::counters::placement(operation),
            Some((
                ObjectSet::One(ObjectRef::Source | ObjectRef::EventSubject),
                crate::CounterKind::PlusOnePlusOne,
                1
            ))
        ),
        _ => false,
    }
}

fn controlled_enchantment_count(count: &ir::Expr) -> bool {
    use ir::{ObjectFilter as Filter, ObjectSet, PlayerRef, PlayerSet};
    let ir::Expr::CountObjects(objects) = count else {
        return false;
    };
    matches!(objects.as_ref(), ObjectSet::Zone {
        filter: Filter::AllOf(filters), kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
    } if matches!(filters.as_slice(), [Filter::CardType(CardType::Enchantment), Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))]
        | [Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)), Filter::CardType(CardType::Enchantment)]))
}

fn controlled_enchanted_draw(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{
        DamageGrouping, DamageKind, DamageRecipients, DamageSubject, Expr::Constant,
        ObjectFilter as Filter, PlayerRef, PlayerSet,
    };
    let ir::EventSpec::Damage(ir::DamageEvent {
        grouping: DamageGrouping::SourceRecipient,
        kind: DamageKind::Combat,
        recipients: DamageRecipients::Players(PlayerSet::All),
        source_kind: ir::ObjectKind::Permanent,
        sources: Filter::AllOf(filters),
        subject: DamageSubject::Source,
    }) = event
    else {
        return None;
    };
    if !unannounced(announcement)
        || filters.len() != 3
        || !filters
            .iter()
            .any(|f| matches!(f, Filter::CardType(CardType::Creature)))
        || !filters
            .iter()
            .any(|f| matches!(f, Filter::State(ir::ObjectState::Enchanted)))
        || !filters.iter().any(|f| {
            matches!(
                f,
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        || !matches!(
            operation,
            ir::Operation::Draw {
                players: PlayerSet::One(PlayerRef::AbilityController),
                amount: Constant(1)
            }
        )
    {
        return None;
    }
    crate::compiler_virtuous_role::controlled_enchanted_draw()
}
