//! Paid and triggered operations of the holder of a granted ability.

use oracle_ir_grammar::model::{ir, mtg_types::SubType};
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

use crate::{
    ActivationSpec, CounterKind, EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec,
    ManaColor, NumberExpr, NumberQuery, NumberVariable, PermanentType, ResolutionNumberExpression,
    TargetSpecPredicate,
    ability_spec::{activated_effects, one},
};

use super::super::{
    Lowered, Source, activation, counters, damage, delayed_events, mana, observed_pump,
    single_announced_target, single_operation, spell_program, tokens, unannounced,
    unrestricted_activation,
};
use ir::PlayerRef;
use ir::{EventSpec, Expr, Instruction::Effect, ObjectFilter, ObjectRef, ObjectSet, Operation};

pub(super) fn named_token(ability: &ir::Ability) -> Option<Lowered> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !unannounced(announcement) || !unrestricted_activation(limits) {
        return None;
    }
    let (
        ir::TokenSpec {
            amount: Expr::Constant(1),
            words: ir::TokenWords::Rules,
            recipe:
                ir::TokenRecipe::DefinedWithMana {
                    definition,
                    mana_cost,
                },
        },
        false,
    ) = tokens::token_batch(single_operation(body)?)?
    else {
        return None;
    };
    let activation = super::super::activation_costs::mana_and_tap(&cost.parts)?;
    let token = defined_token(definition, mana_cost)?;
    Some(crate::compiler_token_reminder::attached_grant(
        crate::compiler_static::attached_selector(PermanentType::Land),
        activation,
        token,
    ))
}

fn defined_token(
    definition: &ir::TokenDefinition,
    symbols: &[ir::ManaSymbol],
) -> Option<crate::TokenSpec> {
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
        || !matches!(
            card_types.as_slice(),
            [oracle_ir_grammar::model::mtg_types::CardType::Creature]
        )
        || subtypes.is_empty()
    {
        return None;
    }
    let [
        ir::Ability::Static {
            kind:
                ir::StaticKind::CharacteristicDefining {
                    keyword: None,
                    contributes_to_color_identity: true,
                },
            affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
            changes,
        },
    ] = abilities.as_slice()
    else {
        return None;
    };
    let token_source = Source {
        name,
        text: "",
        clause: None,
        entry_choices: &[],
        label: None,
        has_unique_entry_number: false,
    };
    let (ability, _, _) = super::super::characteristics::lower(changes, token_source)?;
    let subtypes = subtypes
        .iter()
        .map(|subtype| tokens::creature_subtype(subtype).map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    let mana_cost = super::super::casting::parsed_mana_symbols(symbols)?;
    let colors = crate::catalog_builder::colors_from_cost(&mana_cost);
    Some(crate::TokenSpec {
        mana_cost: Some(mana_cost),
        transform_into: None,
        entry_mode: crate::TokenEntryMode::Standard,
        name: name.clone(),
        copy_target: false,
        colors: crate::ManaColor::ALL
            .into_iter()
            .filter(|color| colors.contains(*color))
            .collect(),
        supertypes: Vec::new(),
        permanent_types: vec![PermanentType::Creature],
        subtypes,
        power: 0,
        toughness: 0,
        keywords: Vec::new(),
        abilities: vec![ability],
        abilities_as_sentence: true,
        self_reference_is_creature: false,
    })
}

pub(super) fn lower(
    ability: &ir::Ability,
    holder: Option<PermanentType>,
    source: Source<'_>,
) -> Option<Lowered> {
    match ability {
        ir::Ability::Activated {
            origin: ir::ActivationOrigin::Ordinary,
            cost,
            limits,
            announcement,
            body,
        } => {
            if unannounced(announcement) && sacrifice_then_draw_for_granting_controller(body) {
                let (activation, additional) = activation::fixed_cost(cost, limits)?;
                return Some(
                    crate::compiler_activated_granted_sacrifice_draw::sacrifice_and_draw(
                        activation,
                        additional.into_iter().collect(),
                    ),
                );
            }
            let activation = activation::fixed_activation(cost, limits)?;
            if activation.source_disposition.leaves_battlefield() {
                return None;
            }
            if !unrestricted_activation(limits)
                || !activation.taps_source
                || !activation
                    .mana_cost
                    .as_ref()
                    .is_some_and(|cost| cost.symbols.is_empty())
            {
                return None;
            }
            if holder == Some(PermanentType::Creature) {
                if unannounced(announcement) {
                    return lifecycle_tokens(activation, body, source.clause);
                }
                return granting_counter_damage(activation.clone(), announcement, body)
                    .or_else(|| power_exchange(activation, announcement, body));
            }
            mana_and_cascade(activation, announcement, body)
        }
        ir::Ability::Triggered {
            event,
            intervening_if: None,
            limits,
            announcement,
            body,
        } if holder == Some(PermanentType::Creature)
            && unannounced(announcement)
            && limits.total.is_none() =>
        {
            match (limits.per_turn, event) {
                (
                    Some(1),
                    EventSpec::Object {
                        event: ir::ObjectEvent::BecomesUntapped,
                        objects: ObjectFilter::SameObject(ObjectRef::Source),
                    },
                ) => untap_rewards(body),
                (
                    None,
                    EventSpec::Object {
                        event: ir::ObjectEvent::Attacks,
                        objects: ObjectFilter::SameObject(ObjectRef::Source),
                    },
                ) => attack_tokens(body, source.clause),
                _ => None,
            }
        }
        _ => None,
    }
}

fn sacrifice_then_draw_for_granting_controller(body: &ir::Program) -> bool {
    use ir::PlayerSet;
    matches!(body.instructions.as_slice(), [
        Effect { operation: Operation::Sacrifice {
            choose: None,
            objects: ObjectSet::One(ObjectRef::GrantingObject),
            players: PlayerSet::One(PlayerRef::ControllerOf(sacrifice)),
        }, .. },
        Effect { operation: Operation::Draw {
            amount: Expr::Constant(1),
            players: PlayerSet::One(PlayerRef::ControllerOf(draw)),
        }, .. },
    ] if matches!(sacrifice.as_ref(), ObjectRef::GrantingObject)
        && matches!(draw.as_ref(), ObjectRef::GrantingObject))
}

pub(in crate::compiler::oracle_grammar::lowering) fn lifecycle_tokens(
    activation: ActivationSpec,
    body: &ir::Program,
    clause: Option<&str>,
) -> Option<Lowered> {
    let [
        Effect {
            result,
            operation: create,
        },
        Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (batch, false) = tokens::token_batch(create)? else {
        return None;
    };
    let ir::TokenSpec {
        amount,
        recipe: ir::TokenRecipe::Defined(token),
        words: ir::TokenWords::CreatingEffect,
    } = batch
    else {
        return None;
    };
    let count = match amount {
        Expr::ObjectProperty {
            object: ObjectRef::Source,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        } => ResolutionNumberExpression::SourcePower,
        Expr::Constant(value)
            if (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value) =>
        {
            ResolutionNumberExpression::Constant(*value)
        }
        _ => return None,
    };
    let Operation::Move {
        objects: ObjectSet::Created(receipt),
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = single_operation(delayed_events::next_end_step(delayed)?)?
    else {
        return None;
    };
    if receipt.0 != result.0
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    Some((
        activated_effects(
            activation,
            Vec::new(),
            vec![
                EffectSpec::CreateToken {
                    count,
                    token: tokens::creature(token, clause)?,
                },
                EffectSpec::ScheduleEffect {
                    unless_paid: None,
                    boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
                    effect: crate::ScheduledPayload::Resolve(Box::new(
                        EffectSpec::RelocateTokensCreatedBySource,
                    )),
                },
            ],
            None,
        ),
        "activated.create_defined_token",
        "turn.schedule_typed_effect",
    ))
}

fn granting_counter_damage(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_announced_target(announcement)?;
    let (
        recipients,
        Expr::CountCounters {
            recipients: counted,
            information: ir::Information::CurrentOrLastKnown,
            kind: Some(kind),
        },
    ) = damage::from_source(single_operation(body)?)?
    else {
        return None;
    };
    if !matches!(
        counted.as_ref(),
        ir::Recipients::Objects(ObjectSet::One(ObjectRef::GrantingObject))
    ) || damage::target(target, recipients)? != TargetSpecPredicate::AttackingOrBlockingCreature
    {
        return None;
    }
    Some((
        activated_effects(
            activation,
            vec![one(TargetSpecPredicate::AttackingOrBlockingCreature)],
            vec![EffectSpec::Primitive(EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Extension(NumberQuery::GrantingObjectCounterCount(
                    super::super::permanents::counter(kind)?,
                )),
                recipient: EffectRecipient::Target,
            })],
            None,
        ),
        "activated.attached_source_counter_damage_to_target",
        "counter.attached_source_count_target_damage",
    ))
}

fn target_object(object: &ObjectRef) -> bool {
    matches!(
        object,
        ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

pub(in crate::compiler::oracle_grammar::lowering) fn power_exchange(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = spell_program::creature_filter(single_announced_target(announcement)?)?;
    if target != TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]) {
        return None;
    }
    let [
        Effect {
            operation: there, ..
        },
        Effect {
            operation: back, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let damage_pair = |operation: &Operation, reverse| {
        let Operation::DealDamage {
            source,
            recipients: ir::Recipients::Objects(ObjectSet::One(recipient)),
            amount:
                Expr::ObjectProperty {
                    object,
                    property: ir::Property::Power,
                    information: ir::Information::CurrentOrLastKnown,
                },
            preventable: true,
            rider: None,
            additional: additional_damage,
        } = operation
        else {
            return false;
        };
        if !additional_damage.is_empty() {
            return false;
        }
        if reverse {
            target_object(source) && target_object(object) && matches!(recipient, ObjectRef::Source)
        } else {
            matches!(source, ObjectRef::Source)
                && matches!(object, ObjectRef::Source)
                && target_object(recipient)
        }
    };
    if !damage_pair(there, false) || !damage_pair(back, true) {
        return None;
    }
    let deal = |recipient| {
        EffectSpec::Primitive(EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Variable(NumberVariable::Star),
            recipient,
        })
    };
    Some((
        activated_effects(
            activation,
            vec![one(target)],
            vec![deal(EffectRecipient::Target), deal(EffectRecipient::Source)],
            None,
        ),
        "activated.targeted_power_exchange",
        "damage.targeted_power_exchange",
    ))
}

fn mana_and_cascade(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_announced_target(announcement)?;
    if !spell_program::plain_player(target) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::AddMana {
                    players,
                    mana:
                        ir::ManaProduction::Repeat {
                            amount: Expr::Constant(2),
                            choice: ir::ManaChoiceTiming::Once,
                            production,
                        },
                    restriction: None,
                },
            ..
        },
        Effect {
            operation:
                Operation::ChangeSpell {
                    subject:
                        ir::SpellSubject::Next {
                            player:
                                PlayerRef::Target {
                                    slot: ir::TargetSlot(0),
                                    index: 0,
                                },
                            spells: ObjectFilter::Any,
                            this_turn: true,
                            from_hand: false,
                        },
                    changes,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ir::ManaProduction::ChooseOne(options) = production.as_ref() else {
        return None;
    };
    let [ir::Change::GrantAbility(cascade)] = changes.as_slice() else {
        return None;
    };
    let options = options
        .iter()
        .map(mana::fixed_mana_unit)
        .collect::<Option<Vec<_>>>()?;
    let colors = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
    if options.len() != colors.len()
        || !colors.iter().all(|color| options.contains(color))
        || !spell_program::first_player(players)
        || !super::is_unparameterized(cascade, ir::Mechanic::Cascade)
    {
        return None;
    }
    Some((
        activated_effects(
            activation,
            vec![one(TargetSpecPredicate::Player)],
            vec![
                EffectSpec::Primitive(EffectPrimitive::ProduceResources {
                    choices: colors.into_iter().map(|color| vec![color; 2]).collect(),
                    recipient: crate::ResourceRecipient::ActivatingPlayer,
                    stored_kind: None,
                    dynamic_count: None,
                    validation: false,
                }),
                EffectSpec::ScheduledSpellAbility {
                    recipient: EffectRecipient::Target,
                    effect: Box::new(EffectSpec::Cascade),
                },
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_player_mana_then_next_spell_cascade",
        "mana.target_player_next_spell_cascade",
    ))
}

fn untap_rewards(body: &ir::Program) -> Option<Lowered> {
    let [
        Effect {
            operation: place, ..
        },
        Effect {
            operation: life, ..
        },
        Effect {
            operation: cards, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (ObjectSet::One(ObjectRef::Source), kind, amount) = counters::placement(place)? else {
        return None;
    };
    (amount > 0).then_some(())?;
    crate::compiler_triggers::inspired::trigger(
        Vec::new(),
        vec![
            counters::effect(kind, amount, EffectRecipient::Source),
            observed_pump::controller_life(life)?,
            spell_program::branches::draw(spell_program::branches::draw_count(cards)?),
        ],
        None,
        false,
        true,
    )
}

fn attack_tokens(body: &ir::Program, clause: Option<&str>) -> Option<Lowered> {
    let [
        Effect {
            result,
            operation: create,
        },
        Effect {
            operation: Operation::PutCounters { placements },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (EffectSpec::CreateToken { token, .. }, tokens::Recipe::Creature, 1) =
        tokens::creation(create, clause)?
    else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: ir::Recipients::Objects(ObjectSet::Created(receipt)),
            kind,
            amount: Expr::CountObjects(counted),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    if receipt.0 != result.0
        || super::super::permanents::counter(kind)? != CounterKind::PlusOnePlusOne
    {
        return None;
    }
    let ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ObjectFilter::AllOf(filters),
    } = counted.as_ref()
    else {
        return None;
    };
    let [
        ObjectFilter::AnyOf(types),
        ObjectFilter::Not(excluded),
        ObjectFilter::AttachedTo(holder),
    ] = filters.as_slice()
    else {
        return None;
    };
    if !matches!(
        types.as_slice(),
        [
            ObjectFilter::Subtype(SubType::Aura),
            ObjectFilter::Subtype(SubType::Equipment)
        ]
    ) || !matches!(
        excluded.as_ref(),
        ObjectFilter::SameObject(ObjectRef::GrantingObject)
    ) || !matches!(holder.as_ref(), ObjectFilter::SameObject(ObjectRef::Source))
    {
        return None;
    }
    Some(crate::compiler_triggers::attached_attack_attachment_counters::token_on_attack(token))
}
