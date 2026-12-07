//! Hand reveals with a choice scoped to the revealed objects.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    TargetSpecPredicate, TriggerSubject,
};

use super::{
    Lowered, aura, is_source_entry, lone_target_slot, single_announced_target, unannounced,
};

pub(super) fn exile_observed_card(
    event: &ir::EventSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{ObjectRef, ObjectSet};
    if !controller_discards(event) {
        return None;
    }
    let ir::Operation::Move {
        objects: ObjectSet::One(ObjectRef::Query { objects, index: 0 }),
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    (matches!(objects.as_ref(), ObjectSet::InZone { objects, zone: ir::EventZone::Graveyard }
        if matches!(objects.as_ref(), ObjectSet::One(ObjectRef::Discarded)))
        && qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty())
    .then(crate::compiler_discard_trigger::exile_discarded_card)
}

pub(super) fn controller_discards(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Discard {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            cards: ir::ObjectFilter::Any,
            source_only: false,
            kind: ir::DiscardKind::Any,
            grouping: ir::DiscardGrouping::Card,
        }
    )
}

pub(super) fn activated(
    activation: crate::ActivationSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::Discard {
        players,
        amount: ir::Expr::Constant(1),
        random: false,
    } = operation
    else {
        return None;
    };
    (activation.timing == crate::ActivationTiming::ControllerTurn
        && activation.authority == crate::ActivationAuthority::Controller
        && super::spell_program::first_player(players)
        && super::spell_program::plain_player(single_announced_target(announcement)?))
    .then(|| crate::compiler_discard::controller_turn_discard(activation))
}

pub(super) fn look_and_optional_nonland_on_entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Count, EventZone, Expr::Constant, Instruction, ObjectFilter as Filter, ObjectKind,
        ObjectSet, Operation, PlayerRef, PlayerRef::AbilityController, PlayerSet::One, ZoneScope,
    };
    if !is_source_entry(event)
        || !super::spell_program::plain_player(single_announced_target(announcement)?)
    {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::LookAt {
                    player: AbilityController,
                    objects:
                        ObjectSet::Zone {
                            filter: Filter::Any,
                            kind: ObjectKind::Card,
                            scope:
                                ZoneScope::Players {
                                    players: One(owner),
                                    zone: EventZone::Hand,
                                },
                        },
                },
            result: seen,
        },
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let target_player = |player: &PlayerRef| {
        matches!(
            player,
            PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
    };
    if !target_player(owner) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    constraints,
                    count: Count::AsManyAsCan(Constant(1)),
                    objects:
                        ObjectSet::Matching {
                            objects,
                            filter: Filter::AllOf(filters),
                        },
                },
            result: selected,
        },
        Instruction::Effect {
            operation:
                Operation::DiscardObjects {
                    objects: ObjectSet::Selected(discarded),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ([Filter::Not(excluded), Filter::OwnedBy(One(card_owner))]
    | [Filter::OwnedBy(One(card_owner)), Filter::Not(excluded)]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(excluded.as_ref(), Filter::CardType(CardType::Land))
        || !target_player(card_owner)
        || selected.0 != discarded.0
        || !constraints.is_empty()
        || !matches!(objects.as_ref(), ObjectSet::InZone {
            objects, zone: EventZone::Hand,
        } if matches!(objects.as_ref(), ObjectSet::Observed(observed) if observed.0 == seen.0))
    {
        return None;
    }
    crate::compiler_triggers::entry_optional_hand_discard::look_and_optional_nonland_discard()
}

pub(super) fn triggered(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{
        DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject, EventSpec,
        EventZone, Expr::Constant, ObjectFilter, ObjectKind, ObjectRef, PlayerRef, PlayerSet,
    };
    let ir::Operation::Discard {
        players,
        amount: Constant(count),
        random,
    } = operation
    else {
        return None;
    };
    let count = i64::from(super::spell_program::bounded_count(*count)?);
    if is_source_entry(event)
        && source_type == Some(PermanentType::Creature)
        && unannounced(announcement)
        && !random
        && matches!(
            players,
            PlayerSet::OpponentsOf(PlayerRef::AbilityController)
        )
    {
        return Some(crate::compiler_entry_discard::opponents_discard(
            count, None,
        ));
    }
    if host.is_some_and(aura::Host::creature)
        && matches!(event, EventSpec::ZoneChange {
            from: Some(EventZone::Battlefield), to: EventZone::Graveyard,
            objects: ObjectFilter::SameObject(host),
        } if attached(host))
        && super::spell_program::first_player(players)
        && super::spell_program::plain_player(single_announced_target(announcement)?)
        && !random
        && count == 2
    {
        return Some(crate::compiler_triggers::attached_death_discard::targeted_discard(count));
    }
    if !unannounced(announcement) || !damaged_player(players) {
        return None;
    }
    let EventSpec::Damage(DamageEvent {
        source_kind: ObjectKind::Permanent,
        sources: ObjectFilter::SameObject(dealer),
        recipients: DamageRecipients::Players(affected),
        kind,
        grouping: DamageGrouping::SourceRecipient,
        subject: DamageSubject::Source,
    }) = event
    else {
        return None;
    };
    let (subject, filter, syntax, mechanic) = match (dealer, affected, kind, *random, count) {
        (ObjectRef::Source, PlayerSet::All, DamageKind::Any | DamageKind::Combat, false, 1)
            if source_type == Some(PermanentType::Creature) =>
        {
            (
                if matches!(kind, DamageKind::Combat) {
                    TriggerSubject::SourceCombatDamage
                } else {
                    TriggerSubject::Source
                },
                TargetSpecPredicate::Player,
                "trigger.source_damages_player_chosen_discard",
                "trigger.damage_player_chosen_discard",
            )
        }
        (
            ObjectRef::Source,
            PlayerSet::OpponentsOf(PlayerRef::AbilityController),
            DamageKind::Any,
            true,
            1,
        ) if source_type == Some(PermanentType::Creature) => (
            TriggerSubject::Source,
            TargetSpecPredicate::OpponentPlayer,
            "trigger.source_damages_opponent_random_discard",
            "trigger.damage_opponent_random_discard",
        ),
        (dealer, PlayerSet::All, DamageKind::Any, false, 2)
            if attached(dealer) && host.is_some_and(aura::Host::creature) =>
        {
            (
                TriggerSubject::AttachedObject,
                TargetSpecPredicate::Player,
                "trigger.attached_creature_damages_player_discard_two",
                "trigger.attached_damage_player_chosen_discard",
            )
        }
        _ => return None,
    };
    let recipient = EffectRecipient::TriggerEventPlayer;
    let amount = NumberExpr::Constant(count);
    let effect = if *random {
        EffectSpec::RandomDiscard {
            count: amount,
            recipient,
        }
    } else {
        EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
            count: amount,
            player: recipient,
            chooser: recipient,
        })
    };
    Some((
        crate::compiler_triggers::damage_trigger_ast(subject, Some(filter), effect),
        syntax,
        mechanic,
    ))
}

fn attached(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

pub(super) fn damaged_player(players: &ir::PlayerSet) -> bool {
    // With a player-only source/recipient group, the contract binds a
    // singular player recipient independently of its object subject.
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::EventSubject) | ir::PlayerSet::DamageRecipients
    )
}

pub(super) fn revealed_nonland_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let spell = revealed_nonland_spell(announcement, body)?;
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    crate::compiler_discard_revealed_hosts::activation(
        activation,
        additional.into_iter().collect(),
        spell,
    )
}

pub(super) fn revealed_nonland_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    revealed_nonland_instructions(announcement, &body.instructions)
}

pub(super) fn revealed_nonland_instructions(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{EventZone::Hand, Instruction::Effect, ObjectFilter, ObjectSet, Operation};
    use ir::{PlayerRef::AbilityController, PlayerRef::Target, PlayerSet};
    let target = lone_target_slot(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(AbilityController))
        )
    {
        return None;
    }
    let [
        Effect {
            result: reveal_result,
            operation:
                Operation::Reveal {
                    objects:
                        ObjectSet::Zone {
                            scope:
                                ir::ZoneScope::Players {
                                    zone: Hand,
                                    players:
                                        PlayerSet::One(Target {
                                            slot: ir::TargetSlot(0),
                                            index: 0,
                                        }),
                                },
                            kind: ir::ObjectKind::Card,
                            filter: ObjectFilter::Any,
                        },
                },
        },
        Effect {
            result: choice_result,
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Matching {
                            objects,
                            filter: ObjectFilter::AllOf(filters),
                        },
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
        },
        Effect {
            operation:
                Operation::DiscardObjects {
                    objects: ObjectSet::Selected(discarded),
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let ObjectSet::InZone {
        objects,
        zone: Hand,
    } = objects.as_ref()
    else {
        return None;
    };
    if !matches!(objects.as_ref(), ObjectSet::Observed(observed) if observed.0 == reveal_result.0)
        || choice_result.0 != discarded.0
        || !constraints.is_empty()
    {
        return None;
    }
    let (
        ObjectFilter::Not(excluded),
        ObjectFilter::OwnedBy(PlayerSet::One(Target {
            slot: ir::TargetSlot(0),
            index: 0,
        })),
    ) = (match filters.as_slice() {
        [excluded @ ObjectFilter::Not(_), owner] | [owner, excluded @ ObjectFilter::Not(_)] => {
            (excluded, owner)
        }
        _ => return None,
    })
    else {
        return None;
    };
    matches!(excluded.as_ref(), ObjectFilter::CardType(CardType::Land))
        .then(crate::compiler_discard_revealed::spell)
}

pub(super) fn source_entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let (AbilityAst::SpellEffects(spell), _, mechanic) =
        revealed_nonland_spell(announcement, body)?
    else {
        return None;
    };
    Some(crate::compiler_discard_revealed_hosts::source_entry(
        spell, mechanic,
    ))
}

pub(super) fn optional_entry(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![optional_discard_draw(body)?],
        ),
        "trigger.source_entry_optional_discard_draw",
        "card_flow.source_entry_optional_discard_draw",
    ))
}

pub(super) fn optional_discard_draw(body: &ir::Program) -> Option<crate::EffectSpec> {
    let (count, true) = resolving_discard_draw(body)? else {
        return None;
    };
    Some(crate::EffectSpec::Primitive(
        crate::EffectPrimitive::DiscardOneThenDraw {
            discard: vizier_content_text::effect::DiscardSelection::OneIfPossible,
            count: crate::NumberExpr::Constant(i64::from(count)),
            recipient: crate::EffectRecipient::AbilityController,
            optional: true,
        },
    ))
}

pub(super) fn discard_draw_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let (count, false) = resolving_discard_draw(body)? else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some(
        crate::compiler_discard_followup::discard_then_draw_activation(
            activation,
            additional.into_iter().collect(),
            count,
        ),
    )
}

fn resolving_discard_draw(body: &ir::Program) -> Option<(u16, bool)> {
    use ir::{CostPart, Expr::Constant, Instruction, Operation, PlayerRef::AbilityController};
    let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player: AbilityController,
                    cost,
                    optional,
                },
            result,
        },
        Instruction::If {
            condition: ir::Condition::PaymentChosen(paid),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != paid.0
        || !otherwise.instructions.is_empty()
        || !matches!(
            cost.parts.as_slice(),
            [CostPart::Discard {
                count: Constant(1),
                filter: ir::ObjectFilter::Any,
                random: false,
            }]
        )
    {
        return None;
    }
    let Operation::Draw {
        players: ir::PlayerSet::One(AbilityController),
        amount: Constant(count),
    } = super::single_operation(then)?
    else {
        return None;
    };
    Some((super::spell_program::bounded_count(*count)?, *optional))
}
