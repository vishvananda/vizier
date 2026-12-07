//! Activated animations and base-stat changes with a fixed duration.

use oracle_ir::vocabulary::CreatureType;
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType, SuperType},
};

use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, BasePowerToughnessValue, CardTypeChangeMode,
    EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    ReplacementEffectSpec, StaticPermanentEffect, TargetSpecControllerRelation,
    TargetSpecPredicate,
    ability_spec::{activated_effects, one},
};

use super::{
    Lowered, activation, aura, color, first_target, life_triggers,
    qualified_aura_host::QualifiedHost, single_operation, single_target, spell_program,
    target_domain, unannounced,
};

pub(super) fn lower(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{Change, Expr, ObjectRef, ObjectSet};
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let duration = match duration {
        ir::Duration::EndOfTurn => EffectDuration::UntilEndOfTurn,
        ir::Duration::EndOfCombat => EffectDuration::UntilEndOfCombat,
        ir::Duration::UntilNext {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        } => EffectDuration::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Upkeep,
        },
        _ => return None,
    };

    if unannounced(announcement) {
        if matches!(objects, ObjectSet::One(ObjectRef::Source)) {
            let (value, types) = changes.split_first()?;
            let value = fixed_stats(value)?;
            let (subtype, type_change) = match types {
                [
                    Change::AddCardType(CardType::Artifact),
                    Change::AddCardType(CardType::Creature),
                ] => (None, CardTypeChangeMode::RetainExisting),
                [
                    Change::Subtypes(edit),
                    Change::AddCardType(CardType::Artifact),
                    Change::AddCardType(CardType::Creature),
                ] => {
                    let (name, type_change) = match edit {
                        ir::SubtypeEdit::Add(subtypes) => {
                            let [subtype] = subtypes.as_slice() else {
                                return None;
                            };
                            (
                                added_creature_type_name(subtype)?,
                                CardTypeChangeMode::RetainExisting,
                            )
                        }
                        ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(subtypes)) => {
                            let [subtype] = subtypes.as_slice() else {
                                return None;
                            };
                            (
                                creature_type_name(subtype)?,
                                CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
                            )
                        }
                        _ => return None,
                    };
                    (Some(name.to_owned()), type_change)
                }
                _ => return None,
            };
            return Some(animation(
                activation,
                additional,
                None,
                EffectRecipient::Source,
                duration,
                value,
                change_types(
                    EffectRecipient::Source,
                    vec![PermanentType::Artifact, PermanentType::Creature],
                    subtype,
                    type_change,
                ),
            ));
        }
        if duration != EffectDuration::UntilEndOfTurn {
            return None;
        }
        if matches!(objects, ObjectSet::One(ObjectRef::AttachedToCurrentOrLastKnown(holder)) if matches!(holder.as_ref(), ObjectRef::Source))
        {
            return attached_land(activation, additional, changes, aura_host?);
        }
        let [
            Change::SetBasePowerToughness {
                power: Some(Expr::Constant(power)),
                toughness: Some(Expr::Constant(toughness)),
            },
            Change::AddCardType(CardType::Creature),
        ] = changes.as_slice()
        else {
            return None;
        };
        return controlled_forests(objects).then(|| {
            crate::compiler_activated::land_animation::forest_animation(
                activation,
                additional.into_iter().collect(),
                *power,
                *toughness,
            )
        });
    }
    if !first_target(objects) {
        return None;
    }
    let target = single_target(announcement)?;
    if matches!(
        changes.as_slice(),
        [Change::AddCardType(CardType::Artifact)]
    ) && duration == EffectDuration::UntilEndOfTurn
        && target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        && matches!(&target.filter, ir::ObjectFilter::Any)
    {
        let ast = activated_effects(
            activation,
            vec![one(TargetSpecPredicate::Permanent)],
            vec![change_types(
                EffectRecipient::Target,
                vec![PermanentType::Artifact],
                None,
                CardTypeChangeMode::RetainExisting,
            )],
            Some(duration),
        );
        return Some((
            with_cost(ast, additional),
            "activated.change_card_types",
            "continuous.change_card_types",
        ));
    }
    if let [
        Change::AddCardType(CardType::Artifact),
        Change::AddCardType(CardType::Creature),
        Change::SetBasePowerToughness { power, toughness },
    ] = changes.as_slice()
        && target_mana_value(power.as_ref()?)
        && target_mana_value(toughness.as_ref()?)
    {
        return Some(animation(
            activation,
            additional,
            Some(animation_target(target, PermanentType::Artifact)?),
            EffectRecipient::Target,
            duration,
            BasePowerToughnessValue::RecipientManaValue,
            change_types(
                EffectRecipient::Target,
                vec![PermanentType::Artifact, PermanentType::Creature],
                None,
                CardTypeChangeMode::RetainExisting,
            ),
        ));
    }
    if duration != EffectDuration::UntilEndOfTurn {
        return None;
    }
    if let [stats, Change::AddCardType(CardType::Creature)] = changes.as_slice() {
        return Some(animation(
            activation,
            additional,
            Some(animation_target(target, PermanentType::Land)?),
            EffectRecipient::Target,
            duration,
            fixed_stats(stats)?,
            change_types(
                EffectRecipient::Target,
                vec![PermanentType::Creature],
                None,
                CardTypeChangeMode::RetainExisting,
            ),
        ));
    }
    let [change] = changes.as_slice() else {
        return None;
    };
    let (value, mechanic) = match change {
        Change::SetBasePowerToughness {
            power: Some(Expr::Constant(power)),
            toughness: None,
        } => (
            BasePowerToughnessValue::Fixed {
                power: NumberExpr::Constant(*power),
                toughness: None,
            },
            "continuous.set_base_power_until_end_of_turn",
        ),
        _ => (
            fixed_stats(change)?,
            "continuous.set_base_power_toughness_until_end_of_turn",
        ),
    };
    let ast = activated_effects(
        activation,
        vec![one(spell_program::creature_filter(target)?)],
        vec![set_stats(EffectRecipient::Target, value)],
        Some(duration),
    );
    Some((with_cost(ast, additional), "activated.effects", mechanic))
}

fn fixed_stats(change: &ir::Change) -> Option<BasePowerToughnessValue> {
    let ir::Change::SetBasePowerToughness {
        power: Some(ir::Expr::Constant(power)),
        toughness: Some(ir::Expr::Constant(toughness)),
    } = change
    else {
        return None;
    };
    Some(BasePowerToughnessValue::Fixed {
        power: NumberExpr::Constant(*power),
        toughness: Some(NumberExpr::Constant(*toughness)),
    })
}

fn target_mana_value(value: &ir::Expr) -> bool {
    matches!(
        value,
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            },
            property: ir::Property::ManaValue,
            information: ir::Information::CurrentOrLastKnown,
        }
    )
}

fn controlled_forests(objects: &ir::ObjectSet) -> bool {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    matches!(objects, ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent, scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: Filter::AllOf(parts),
    } if matches!(parts.as_slice(),
        [Filter::Subtype(SubType::Forest), Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))]
        | [Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)), Filter::Subtype(SubType::Forest)]))
}

fn animation_target(target: &ir::TargetSpec, kind: PermanentType) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter as Filter;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let Filter::AllOf(parts) = &target.filter else {
        return None;
    };
    let mut predicate = crate::compiler_clause_parts::creature_characteristics(
        Vec::new(),
        TargetSpecControllerRelation::Any,
    );
    let TargetSpecPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        excluded_types,
        ..
    } = &mut predicate
    else {
        return None;
    };
    match (kind, parts.as_slice()) {
        (
            PermanentType::Land,
            [
                Filter::CardType(CardType::Land),
                Filter::Supertype(SuperType::Snow),
            ]
            | [
                Filter::Supertype(SuperType::Snow),
                Filter::CardType(CardType::Land),
            ],
        ) => {
            required_supertypes.push("Snow".to_owned());
        }
        (
            PermanentType::Artifact,
            [Filter::CardType(CardType::Artifact), Filter::Not(excluded)]
            | [Filter::Not(excluded), Filter::CardType(CardType::Artifact)],
        ) if matches!(excluded.as_ref(), Filter::CardType(CardType::Creature)) => {
            excluded_types.push(PermanentType::Creature);
        }
        _ => return None,
    }
    *required_types = vec![kind];
    Some(predicate)
}

fn attached_land(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    changes: &[ir::Change],
    host: aura::Host,
) -> Option<Lowered> {
    use ir::Change;
    basic_land_host(host)?;
    let [
        stats,
        Change::Colors {
            mode: ir::ChangeMode::Set,
            colors,
        },
        Change::Subtypes(ir::SubtypeEdit::Add(subtypes)),
        Change::AddCardType(CardType::Creature),
        rider @ ..,
    ] = changes
    else {
        return None;
    };
    let [subtype] = subtypes.as_slice() else {
        return None;
    };
    let [mana] = colors.as_slice() else {
        return None;
    };
    let color = EffectSpec::SetColor(color(mana)?);
    let recipient = EffectRecipient::AttachedObject;
    let stats = set_stats(recipient, fixed_stats(stats)?);
    let types = change_types(
        recipient,
        vec![PermanentType::Creature],
        Some(added_creature_type_name(subtype)?.to_owned()),
        CardTypeChangeMode::RetainExisting,
    );
    let (effects, syntax, mechanic) = match rider {
        [] => (
            vec![stats, types, color],
            "activated.attached_object_animation",
            "continuous.attached_object_animation",
        ),
        [Change::GrantKeyword(keyword)] => (
            vec![
                stats,
                types,
                color,
                EffectSpec::GrantKeyword {
                    keyword: super::super::keywords::granted_flag(keyword)?,
                    recipient,
                },
            ],
            "activated.attached_object_animation",
            "continuous.attached_object_animation",
        ),
        [Change::GrantAbility(grant)] => {
            let (granted, granted_syntax, granted_mechanic) = attached_land_grant(grant)?;
            (
                vec![
                    types,
                    color,
                    stats,
                    EffectSpec::GiveAbility {
                        recipient,
                        granted: Box::new(granted),
                        granted_syntax,
                        granted_mechanic,
                        granted_ability_ordinal: 0,
                    },
                ],
                "activated.attached_land_animation",
                "continuous.attached_land_animation",
            )
        }
        _ => return None,
    };
    let ast = activated_effects(
        activation,
        Vec::new(),
        effects,
        Some(EffectDuration::UntilEndOfTurn),
    );
    Some((with_cost(ast, additional), syntax, mechanic))
}

fn attached_land_grant(ability: &ir::Ability) -> Option<Lowered> {
    match ability {
        ir::Ability::Activated {
            origin: ir::ActivationOrigin::Ordinary,
            cost,
            limits,
            announcement,
            body,
        } => {
            let operation = single_operation(body)?;
            if !matches!(operation, ir::Operation::CreateContinuousEffect {
                source: ir::ObjectRef::Source,
                affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                changes,
                duration: ir::Duration::EndOfTurn,
                evaluation: ir::EffectEvaluation::Snapshot,
            } if matches!(changes.as_slice(), [ir::Change::Pump { .. }]))
            {
                return None;
            }
            activation::ordinary(cost, limits, announcement, operation, None)
        }
        ir::Ability::Triggered {
            event,
            intervening_if: None,
            limits:
                ir::TriggerLimits {
                    per_turn: None,
                    total: None,
                },
            announcement,
            body,
        } if unannounced(announcement)
            && matches!(
                event,
                ir::EventSpec::Damage(ir::DamageEvent {
                    sources: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                    ..
                })
            ) =>
        {
            life_triggers::damage(
                event,
                single_operation(body)?,
                Some(PermanentType::Creature),
                None,
            )
        }
        _ => None,
    }
}

pub(super) fn basic_land_host(host: aura::Host) -> Option<&'static str> {
    let aura::Host::Qualified(QualifiedHost::Subtype(label)) = host else {
        return None;
    };
    matches!(label, "Plains" | "Island" | "Swamp" | "Mountain" | "Forest").then_some(label)
}

macro_rules! creature_names {
    ($($subtype:ident => $name:literal,)+) => {
        pub(in super::super) fn creature_type_name(subtype: &CreatureType) -> Option<&'static str> {
            match subtype {
                $(CreatureType::$subtype => Some($name),)+
                _ => None,
            }
        }

        pub(in super::super) fn added_creature_type_name(subtype: &SubType) -> Option<&'static str> {
            match subtype {
                $(SubType::$subtype => Some($name),)+
                _ => None,
            }
        }
    };
}

creature_names! {
    AssemblyWorker => "Assembly-Worker",
    Angel => "Angel",
    Assassin => "Assassin",
    Beast => "Beast",
    Boar => "Boar",
    Citizen => "Citizen",
    Coward => "Coward",
    Detective => "Detective",
    Demon => "Demon",
    Dragon => "Dragon",
    Elemental => "Elemental",
    Elk => "Elk",
    Fish => "Fish",
    Flagbearer => "Flagbearer",
    Frog => "Frog",
    Giant => "Giant",
    Goblin => "Goblin",
    Golem => "Golem",
    Human => "Human",
    Insect => "Insect",
    Monk => "Monk",
    Ooze => "Ooze",
    Orc => "Orc",
    Plant => "Plant",
    Spirit => "Spirit",
    Symbiote => "Symbiote",
    Treefolk => "Treefolk",
    Wall => "Wall",
    Zombie => "Zombie",
}

pub(super) fn static_attached_land(
    host: aura::Host,
    changes: &[ir::Change],
    clause: Option<&str>,
) -> Option<Lowered> {
    use ir::{Change, ChangeMode, Expr};
    if !host.land() {
        return None;
    }
    let [
        Change::SetBasePowerToughness {
            power: Some(Expr::Constant(power)),
            toughness: Some(Expr::Constant(toughness)),
        },
        rest @ ..,
    ] = changes
    else {
        return None;
    };
    let (colors, rest) = match rest {
        [
            Change::Colors {
                mode: ChangeMode::Set,
                colors,
            },
            rest @ ..,
        ] if !colors.is_empty() => (colors.iter().map(color).collect::<Option<Vec<_>>>()?, rest),
        _ => (Vec::new(), rest),
    };
    let [
        Change::Subtypes(ir::SubtypeEdit::Add(subtypes)),
        Change::AddCardType(CardType::Creature),
        keywords @ ..,
    ] = rest
    else {
        return None;
    };
    let [subtype] = subtypes.as_slice() else {
        return None;
    };
    // The AST represents both printed forms as additive type changes.
    // Preserve the inline "still a land" form in the catalog's renderer.
    let inline_retention = keywords.is_empty()
        && colors.len() == 1
        && clause.is_some_and(|clause| clause.ends_with(" creature that's still a land."));
    let mut card_types = vec![PermanentType::Creature];
    let (syntax, mechanic) = if inline_retention {
        card_types.push(PermanentType::Land);
        (
            "static.attached_land_characteristics",
            "continuous.attached_land_characteristics",
        )
    } else {
        (
            "static.attached_base_characteristics",
            "continuous.attached_characteristics",
        )
    };
    let mut effects = vec![StaticPermanentEffect::ChangeCardTypes {
        card_types,
        subtype: Some(added_creature_type_name(subtype)?.to_owned()),
        type_change: CardTypeChangeMode::RetainExisting,
    }];
    if !colors.is_empty() {
        effects.push(StaticPermanentEffect::SetColors(colors));
    }
    effects.push(StaticPermanentEffect::SetBasePowerToughness {
        power: *power,
        toughness: *toughness,
    });
    for keyword in keywords {
        let Change::GrantKeyword(keyword) = keyword else {
            return None;
        };
        effects.push(StaticPermanentEffect::GrantKeyword(
            super::super::keywords::granted_flag(keyword)?,
        ));
    }
    let mut selector = crate::compiler_static::attached_selector(PermanentType::Land);
    if let Some(label) = basic_land_host(host) {
        selector.subtypes.push(label.to_owned());
    }
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects,
        }),
        syntax,
        mechanic,
    ))
}

pub(super) fn replace_attached_destruction(body: &ir::Program) -> Option<Lowered> {
    use ir::{Change, Instruction::Effect, ObjectRef, ObjectSet, Operation};
    let [
        Effect {
            operation:
                Operation::ModifyEvent {
                    change: ir::EventChange::Cancel,
                },
            ..
        },
        Effect {
            operation:
                Operation::Sacrifice {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    objects: ObjectSet::One(ObjectRef::Source),
                    choose: None,
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::EventSubject)),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    matches!(
        changes.as_slice(),
        [Change::GrantKeyword(ir::Keyword::Indestructible)]
    )
    .then(|| {
        (
            crate::ability_spec::static_effect_ast(EffectSpec::ReplacementEffect(
                ReplacementEffectSpec::AuraSacrificeForIndestructible,
            )),
            "replacement.attached_land_aura_sacrifice_indestructible",
            "destruction.aura_sacrifice_indestructible",
        )
    })
}

fn animation(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    target: Option<TargetSpecPredicate>,
    recipient: EffectRecipient,
    duration: EffectDuration,
    value: BasePowerToughnessValue,
    type_effect: EffectSpec,
) -> Lowered {
    let ast = activated_effects(
        activation,
        target.map(one).into_iter().collect(),
        vec![type_effect, set_stats(recipient, value)],
        Some(duration),
    );
    (
        with_cost(ast, additional),
        "activated.change_characteristics",
        "continuous.change_characteristics",
    )
}

fn change_types(
    recipient: EffectRecipient,
    card_types: Vec<PermanentType>,
    subtype: Option<String>,
    type_change: CardTypeChangeMode,
) -> EffectSpec {
    EffectSpec::ChangeCardTypes {
        recipient,
        card_types,
        subtype,
        type_change,
    }
}

fn set_stats(recipient: EffectRecipient, value: BasePowerToughnessValue) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::SetBaseCharacteristics { recipient, value })
}

fn with_cost(mut ast: AbilityAst, additional: Option<AdditionalCostSpec>) -> AbilityAst {
    if let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ast
    {
        additional_costs.extend(additional);
    }
    ast
}

pub(super) fn earthbend_target(target: &ir::TargetSpec) -> bool {
    use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet};
    super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) && matches!(&target.filter, Filter::AllOf(filters)
            if matches!(filters.as_slice(),
                [Filter::CardType(CardType::Land), Filter::ControlledBy(PlayerSet::One(AbilityController))]
                | [Filter::ControlledBy(PlayerSet::One(AbilityController)), Filter::CardType(CardType::Land)]))
}

pub(super) fn earthbend_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
) -> Option<Lowered> {
    use ir::{
        Count, Expr, Instruction::Effect, KeywordAction, ObjectRef, Operation,
        PlayerRef::AbilityController, PlayerSet, TargetSlot,
    };
    let targets = &announcement.targets;
    if announcement.modes.is_some() || targets.is_empty() {
        return None;
    }
    let count = targets.len();
    let (bends, rider) = body.instructions.split_at_checked(count)?;
    let mut effects = Vec::with_capacity(body.instructions.len());
    for (slot, (target, instruction)) in targets.iter().zip(bends).enumerate() {
        let slot = u16::try_from(slot).ok()?;
        let Effect {
            operation:
                Operation::Keyword {
                    actor: PlayerSet::One(AbilityController),
                    action:
                        KeywordAction::Earthbend {
                            amount: Expr::Constant(amount),
                            object:
                                ObjectRef::Target {
                                    slot: TargetSlot(chosen),
                                    index: 0,
                                },
                        },
                },
            ..
        } = instruction
        else {
            return None;
        };
        if target.slot.0 != slot
            || *chosen != slot
            || !matches!(target.count, Count::Exactly(Expr::Constant(1)))
            || target.chooser.is_some()
            || target.players.is_some()
            || target.distribute.is_some()
            || !target.constraints.is_empty()
            || !earthbend_target(target)
        {
            return None;
        }
        effects.push(EffectSpec::Earthbend {
            amount: u16::try_from(*amount).ok()?,
            return_ability_ordinal: 0,
        });
    }
    match rider {
        [] => {}
        [
            Effect {
                operation:
                    Operation::GainLife {
                        players: PlayerSet::One(AbilityController),
                        amount: Expr::Constant(life),
                    },
                ..
            },
        ] => effects.push(EffectSpec::Primitive(EffectPrimitive::LifeGain {
            recipient: EffectRecipient::AbilityController,
            amount: NumberExpr::Constant(i64::from(u16::try_from(*life).ok()?)),
        })),
        _ => return None,
    }
    let (ast, syntax, mechanic) = crate::compiler_earthbend::spell_with_effects(effects);
    Some((
        ast,
        syntax,
        match (reminder, count) {
            (true, 1) => "earthbend.reminder",
            (true, _) => "earthbend.sequence_reminder",
            (false, _) => mechanic,
        },
    ))
}
