//! Bind resolution choices and emit the actions that sample them.

use super::super::{bindings, each_player_choice};
use super::{
    ActionKind, Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, NodeCapability, Operation, Scope,
    ValueType, apply, ir, players, values, vocabulary,
};

/// The any-player payment continuation runs one source-sacrifice program
/// only when every player declines. Lower its unpaid child normally, then
/// validate the executable contract consumed by that continuation.
pub(super) fn any_player_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering, slot| {
        lowering.refuse("Operation", operation, NodeCapability::Slot(slot))
    };
    let ir::Operation::AnyPlayerMayPay {
        players,
        mana,
        paid,
        unpaid,
    } = operation
    else {
        return Err(invalid(lowering, "any-player payment"));
    };
    if scope.resolution != bindings::Resolution::Triggered
        || scope.extent != bindings::Extent::Whole
        || !scope.final_step
        || !scope.emitter.body_is_empty()
        || scope.payment.is_some()
        || scope.bindings.announces()
        || !matches!(players, ir::PlayerSet::All)
    {
        return Err(invalid(lowering, "any-player payment context"));
    }
    let ([ir::Operand::Program(paid)], [ir::Operand::Program(unpaid)]) =
        (paid.as_slice(), unpaid.as_slice())
    else {
        return Err(invalid(lowering, "any-player payment branches"));
    };
    if !paid.instructions.is_empty() {
        return Err(invalid(lowering, "any-player paid branch"));
    }
    let symbols = mana
        .iter()
        .map(|operand| {
            super::super::vocabulary::generic_mana_operand(operand)
                .filter(|amount| *amount > 0)
                .map(crate::ManaSymbol::Generic)
        })
        .collect::<Option<Vec<_>>>()
        .filter(|symbols| !symbols.is_empty())
        .ok_or_else(|| invalid(lowering, "any-player payment mana"))?;

    super::super::body::lower_program(lowering, scope, unpaid)?;
    if scope.payment.is_some() || scope.controller_sacrifice.is_some() || scope.optional_resolution
    {
        return Err(invalid(lowering, "any-player unpaid continuation"));
    }
    let program = scope
        .emitter
        .clone()
        .finish(vizier_rules::ProgramKind::TriggerResolution);
    let [source] = program.parameters.as_slice() else {
        return Err(invalid(lowering, "any-player unpaid program"));
    };
    if !matches!(program.operations.as_slice(), [
        Operation::ValidateTarget { target, target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC },
        Operation::ApplyAction { kind: ActionKind::SacrificeObject, inputs, continuation_slot: None, item_bound: 1 },
        Operation::Return,
    ] if *target == *source && inputs.as_slice() == [*source])
    {
        return Err(invalid(lowering, "any-player unpaid program"));
    }
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::Fixed(crate::ManaCostExpr { symbols }),
        payer: crate::TriggerPlayer::AnyPlayer,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}

/// The deployed batch decision owns the whole resolution and its paid
/// consequence. It offers each opponent one election in APNAP order, then
/// applies damage as a batch and tests whether any election was made.
pub(in crate::oracle_node) fn batch_optional_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    result: &ir::ResultId,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine(
                "optional payments by several players outside damage unless paid",
            ),
        )
    };
    let ir::Operation::BatchOptionalPayments {
        players,
        opportunities,
        binding,
        cost,
        declined,
    } = operation
    else {
        return Err(invalid(lowering));
    };
    if scope.resolution != bindings::Resolution::Triggered
        || scope.extent != bindings::Extent::Whole
        || scope.optional_resolution
        || scope.payment.is_some()
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
        || scope.batch_payment.is_some()
        || result.0 == u32::MAX
        || !matches!(
            players,
            ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
        || !matches!(opportunities, ir::Expr::Constant(1))
        || declined.is_some()
    {
        return Err(invalid(lowering));
    }
    let (sacrifice, damage_cost) = if let [ir::CostPart::Choice(options)] = cost.parts.as_slice() {
        let [sacrifice, damage] = options.as_slice() else {
            return Err(invalid(lowering));
        };
        let [
            ir::CostPart::Sacrifice {
                choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
                objects:
                    ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        kind: ir::ObjectKind::Permanent,
                        filter: ir::ObjectFilter::CardType(kind),
                    },
            },
        ] = sacrifice.parts.as_slice()
        else {
            return Err(invalid(lowering));
        };
        let count = u16::try_from(*count)
            .ok()
            .filter(|n| (1..=MAXIMUM_BOUNDED_ITEMS).contains(n))
            .ok_or_else(|| invalid(lowering))?;
        let kind = vocabulary::permanent_type(kind).ok_or_else(|| invalid(lowering))?;
        (Some((kind, count)), damage)
    } else {
        (None, cost)
    };
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::Bound(payer),
            body,
        },
    ] = damage_cost.parts.as_slice()
    else {
        return Err(invalid(lowering));
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    amount: ir::Expr::Constant(amount),
                    recipients:
                        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Bound(recipient))),
                    preventable: true,
                    rider: None,
                    additional,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return Err(invalid(lowering));
    };
    if payer.0 != binding.0 || recipient.0 != binding.0 || *amount <= 0 || !additional.is_empty() {
        return Err(invalid(lowering));
    }
    scope.batch_payment = Some(bindings::BatchPayment {
        result: result.0,
        damage: *amount,
        sacrifice,
        opponents_only: matches!(
            players,
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        ),
    });
    Ok(())
}

pub(super) fn choose_at_random(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::ChooseAtRandom { kind, options } = operation else {
        unreachable!("dispatched choice")
    };
    let refused = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("player chosen at random for a later instruction"),
        )
    };
    let [ir::Operand::Players(players)] = options.as_slice() else {
        return Err(refused(lowering));
    };
    let opponents = matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    );
    if scope.random_opponent
        || !matches!(kind, ir::ValueKind::Player)
        || !(opponents || matches!(players, ir::PlayerSet::All))
    {
        return Err(refused(lowering));
    }
    // A creature that must attack the drawn opponent keeps its combat
    // program. Each other consumer reads the drawn player.
    if opponents
        && scope.continuous_next
        && scope.resolution == bindings::Resolution::Triggered
        && scope.emitter.body_is_empty()
        && !scope.bindings.announces()
        && scope.bindings.has_source()
    {
        scope.random_opponent = true;
        return Ok(());
    }
    super::super::chosen::ask_player(lowering, scope, operation, opponents, true)
}
pub(super) fn put_chosen_counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::PutChosenCounters { objects, choice } = operation else {
        unreachable!("dispatched counter choice")
    };

    let ir::CounterChoice::RandomMissing(kinds) = choice else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a random counter choice other than among missing kinds"),
        ));
    };
    if scope.resolution != bindings::Resolution::Triggered
        || scope.extent != bindings::Extent::Whole
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
        || !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("random counter source"),
        ));
    }
    let kinds = kinds
        .iter()
        .map(vocabulary::resolved_counter)
        .collect::<Option<Vec<_>>>();
    let Some(kinds) = kinds.and_then(vizier_rules::RandomMissingCounterKinds::new) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("random counter kinds"),
        ));
    };
    for kind in kinds.kinds() {
        scope
            .keywords
            .extend(crate::GrantedKeyword::from_counter(kind));
    }
    let Some(source) = scope.source_object() else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("random counter source"),
        ));
    };
    let whitelist = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::ConstInt {
        out: whitelist,
        value: kinds.operand(),
    });
    apply(
        scope,
        ActionKind::PlaceRandomMissingCounter,
        vec![source, whitelist],
        vizier_rules::RandomMissingCounterKinds::MAXIMUM_LEN,
    );
    Ok(())
}

/// Bind a damage receipt to the immediately following conditional tap. The
/// runtime action tests actual committed damage to the same player, including
/// prevention and replacement, before changing the source's tap state.
pub(in crate::oracle_node) fn damage_receipt_tap(
    scope: &mut Scope,
    instructions: &[ir::Instruction],
) -> Option<Lowered<()>> {
    use vizier_rules::{Capability, ProposalKind};
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients:
                        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
                    amount: ir::Expr::Constant(amount),
                    preventable: true,
                    rider: None,
                    additional,
                },
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
        ..,
    ] = instructions
    else {
        return None;
    };
    if *amount <= 0 || !additional.is_empty() || !otherwise.instructions.is_empty() {
        return None;
    }
    let ir::Condition::Compare {
        left: ir::Expr::CountPlayers(ir::PlayerSet::Intersection(sets)),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value: ir::Expr::Constant(0),
            },
    } = condition
    else {
        return None;
    };
    if !matches!(sets.as_slice(), [ir::PlayerSet::DamagedBy(id), ir::PlayerSet::One(ir::PlayerRef::AbilityController)] if id.0 == result.0)
    {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::SetTapped {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    tapped,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    if scope.resolution != bindings::Resolution::Triggered {
        return None;
    }
    if matches!(
        scope.bindings.source,
        bindings::SourceBinding::Unavailable | bindings::SourceBinding::Departed
    ) {
        return None;
    }
    let player = scope.controller();
    let source = scope.source_object()?;
    let target = scope.emitter.register(ValueType::Target);
    scope.emitter.push(Operation::AsTarget {
        out: target,
        input: player,
    });
    let amount = scope.emitter.constant(*amount);
    let receipt = scope.emitter.register(ValueType::DamageResult);
    scope.emitter.require(Capability::DamageProposal);
    scope.emitter.push(Operation::ProposeEventWithResult {
        out: receipt,
        kind: ProposalKind::Damage,
        inputs: vec![target, amount],
    });
    let value = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: value,
        value: *tapped,
    });
    apply(
        scope,
        ActionKind::SetObjectTappedIfDamageDealtToTarget,
        vec![source, receipt, target, value],
        1,
    );
    Some(Ok(()))
}

/// Discard the named cards that are in a hand, at the same time (rules 608.2c
/// and 701.9a): a chosen card, looked-at cards that a test keeps, or the cards
/// of a hand that a printed filter names. A card
/// that left its hand is a new object, which the instruction does not discard
/// (rule 400.7). Work: one visit of each card of each hand.
pub(super) fn discard_held(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: &ir::ObjectSet,
) -> Lowered<()> {
    // A hand is a zone of cards, which the zone selector reads.
    let (named, maximum) = lowering
        .field("objects", |lowering| {
            super::super::zone_groups::lower_objects(lowering, scope, cards)
        })?
        .into_set(scope);
    let everyone = players::turn_order(scope);
    let held = scope.emitter.register(ValueType::ObjectSet);
    scope
        .emitter
        .require(vizier_rules::Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: held,
        selector: vizier_rules::SelectorKind::ObjectsInHandsOfPlayers,
        inputs: vec![everyone],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let discarded = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::SelectMatching {
        out: discarded,
        objects: held,
        predicate: vizier_rules::ObjectPredicate::InSet { input: 0 },
        inputs: vec![named],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    each_player_choice::discard_each(scope, discarded, maximum);
    Ok(())
}

/// One player discards cards from hand, chosen by that player or at random.
/// One chosen card is `DiscardChosen`, whose decision names one object;
/// more are `TargetHandDiscardByChooser`, whose decision names a list.
pub(super) fn discard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
    random: bool,
) -> Lowered<()> {
    // Collect the private choices in APNAP order, then move all the
    // selected cards at once (101.4, 701.9a).
    use bindings::{Extent, Resolution};
    use vizier_content_magic::DiscardGroup;
    let group = if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        Some(DiscardGroup::Opponents)
    } else if matches!(players, ir::PlayerSet::All) {
        Some(DiscardGroup::All)
    } else {
        None
    };
    if let Some(group) = group
        && matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        )
        && !scope.bindings.announces()
        && scope.extent == Extent::Whole
        && !scope.optional_resolution
        && scope.payment.is_none()
        && !random
        && let ir::Expr::Constant(n @ 1..) = amount
    {
        if *n == 1
            && scope.resolution == Resolution::Triggered
            && group == DiscardGroup::Opponents
            && scope.inspection == Some(super::super::flow::inspection::Stage::Revealed)
        {
            // After a reveal, each opponent's choice resumes inside the
            // turn-order loop. The ordinary batch would repeat the reveal.
            let recipients = players::visited_players(lowering, scope, players)?;
            players::each_player(
                scope,
                recipients,
                players::Timing::TurnOrder,
                |scope, player| {
                    apply(
                        scope,
                        ActionKind::DiscardChosen,
                        vec![player, player],
                        MAXIMUM_BOUNDED_ITEMS,
                    );
                },
            );
            return Ok(());
        }
        scope.controller();
        let kind = if scope.resolution == Resolution::Triggered {
            vizier_rules::ProgramKind::TriggerResolution
        } else {
            vizier_rules::ProgramKind::Resolution
        };
        let program = vizier_content_magic::group_discard_program(kind, group, *n);
        // Beside another instruction the joint choice below serves.
        if scope.emitter.emit_sole_program(program) {
            return Ok(());
        }
    }
    if (super::super::targeted_players::is_group(scope, players)
        || super::super::targeted_players::is_tested(players))
        && !random
        && !values::reads_actor(amount)
        && !matches!(amount, ir::Expr::Constant(n) if *n <= 0 || *n > i64::from(MAXIMUM_BOUNDED_ITEMS))
    {
        // One number for all of them is read before any card moves (rule
        // 608.2h).
        let count = if let ir::Expr::Constant(n) = amount {
            each_player_choice::Bound::Fixed(u16::try_from(*n).unwrap_or(MAXIMUM_BOUNDED_ITEMS))
        } else {
            let value = lowering.field("amount", |lowering| {
                values::lower_int(lowering, scope, amount)
            })?;
            each_player_choice::Bound::Read(value)
        };
        return lowering.field("players", |lowering| {
            super::super::targeted_players::discard(lowering, scope, players, count)
        });
    }
    // Beside other instructions, or among other players than the group
    // procedure serves, the same rule is one joint choice and then one
    // discard of each chosen card. The frame admits only a sequence that the
    // engine can resume.
    if let Some(choosers) = each_player_choice::choosing_players(players)
        // A chosen mode of a spell or a trigger can wait as its own body.
        && (scope.resolution != Resolution::Other || scope.spell_mode || scope.triggered_mode)
        && scope.loop_player.is_none()
        && !scope.optional_resolution
        && scope.payment.is_none()
        && !random
        && !matches!(amount, ir::Expr::Constant(n) if *n <= 0 || *n > i64::from(MAXIMUM_BOUNDED_ITEMS))
    {
        let count = if let ir::Expr::Constant(n) = amount {
            each_player_choice::Bound::Fixed(u16::try_from(*n).unwrap_or(MAXIMUM_BOUNDED_ITEMS))
        } else {
            let value = lowering.field("amount", |lowering| {
                values::lower_int(lowering, scope, amount)
            })?;
            each_player_choice::Bound::Read(value)
        };
        each_player_choice::discard_from_hands(scope, choosers, count);
        return Ok(());
    }
    // Several players discard at random: one draw from each hand, in turn
    // order. The count is one printed number, so no member moves it.
    if random
        && matches!(
            players,
            ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
        && scope.resolution != Resolution::Other
        && scope.loop_player.is_none()
        && let ir::Expr::Constant(n @ 1..) = amount
    {
        let recipients = lowering.field("players", |lowering| {
            players::visited_players(lowering, scope, players)
        })?;
        let count = scope.emitter.constant(*n);
        players::each_player(
            scope,
            recipients,
            players::Timing::TurnOrder,
            |scope, player| {
                apply(
                    scope,
                    ActionKind::DiscardRandom,
                    vec![player, count],
                    MAXIMUM_BOUNDED_ITEMS,
                );
            },
        );
        return Ok(());
    }
    let player = lowering.field("players", |lowering| {
        players::lower_single_player(lowering, scope, players)
    });
    // Discarding the entire hand needs no card choice. The owner
    // whose cards were counted must be the very same bound player.
    if !random
        && let ir::Expr::CountObjects(objects) = amount
        && let ir::ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    players:
                        owner @ ir::PlayerSet::One(
                            ir::PlayerRef::Target { .. }
                            | ir::PlayerRef::AbilityController
                            | ir::PlayerRef::EventSubject,
                        ),
                    zone: ir::EventZone::Hand,
                },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        } = objects.as_ref()
        && let Ok(player) = player.as_ref()
        && *player == players::lower_single_player(lowering, scope, owner)?
    {
        if scope.resolution == Resolution::Spell && scope.emitter.body_is_empty() {
            scope.discarded_hand = Some(*player);
        }
        apply(
            scope,
            ActionKind::DiscardHand,
            vec![*player],
            MAXIMUM_BOUNDED_ITEMS,
        );
        return Ok(());
    }
    // The runtime accepts a targeted ability's private discard choice
    // with any count that its program reads from the target and the state. A
    // battlefield query or a count of past events also needs the ability
    // controller bound through the decision.
    if !random
        && matches!(
            scope.resolution,
            Resolution::Triggered | Resolution::Activated
        )
        && matches!(players, ir::PlayerSet::One(ir::PlayerRef::Target { .. }))
    {
        let battlefield = matches!(amount, ir::Expr::CountObjects(set)
        if matches!(set.as_ref(), ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield), ..
        }));
        let count = if battlefield {
            Some("battlefield count for targeted discard")
        } else if matches!(amount, ir::Expr::EventHistory { .. }) {
            Some("event count for targeted discard")
        } else {
            None
        };
        if let Some(count) = count {
            return Err(lowering.refuse("Expr", amount, NodeCapability::Engine(count)));
        }
    }
    let single = !random && matches!(amount, ir::Expr::Constant(1));
    let count = (!single)
        .then(|| {
            lowering.field("amount", |lowering| {
                values::nonnegative(lowering, scope, amount)
            })
        })
        .transpose();
    let (player, count) = (player?, count?);
    let (kind, inputs) = match count {
        None => (ActionKind::DiscardChosen, vec![player, player]),
        Some(count) if random => (ActionKind::DiscardRandom, vec![player, count]),
        Some(count) => (
            ActionKind::TargetHandDiscardByChooser,
            vec![player, player, count],
        ),
    };
    apply(scope, kind, inputs, MAXIMUM_BOUNDED_ITEMS);
    Ok(())
}

/// A draw can consume a zone-change receipt inside its bound player
/// loop. Independent draws still use the ordinary proposal path.
pub(super) fn draw(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    if let Some((result, selected, maximum)) = scope.exile_draw {
        let Some(binding) = scope.exile_draw_loop else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("exile draw player loop"),
            ));
        };
        if !matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(id)) if id.0 == binding)
            || !values::previous_controller_count(amount, result, binding)
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("exile draw receipt"),
            ));
        }
        scope.exile_draw = None;
        let mode = scope.emitter.constant(i64::from(
            vizier_rules::ObjectSetZoneChangeMode::ExileAndDraw.tag(),
        ));
        apply(
            scope,
            ActionKind::ObjectSetZoneChange,
            vec![selected, mode],
            maximum,
        );
        Ok(())
    } else {
        super::propose_player_amount(lowering, scope, players, amount, super::Proposal::Draw)
    }
}

pub(super) fn choose_value(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::ChooseValue {
        choosers,
        kind,
        terms,
    } = operation
    else {
        unreachable!("choice dispatch")
    };
    if scope.in_repeated_choice {
        super::super::body::repeated_choice::choice(
            lowering, scope, operation, choosers, *kind, terms,
        )
    } else {
        super::super::chosen::bind(lowering, scope, operation, choosers, *kind, terms)
    }
}

/// A choice belongs to the process that is open, or to the general owner.
pub(super) fn choose_objects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::ChooseObjects {
        player,
        objects,
        count,
        constraints,
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    if scope.private_hand_choice.is_some() {
        return super::super::hand_choice::choose_event_hand(lowering, scope, operation);
    }
    if scope.player_control_choice.is_some() {
        return super::players_do::choose(lowering, scope, operation);
    }
    if super::super::cloak::bind_choice(scope, operation) {
        return Ok(());
    }
    let held = super::super::choose::Choice {
        player,
        objects,
        count,
        constraints,
    };
    if let Some(result) = super::super::card_sets::choose(lowering, scope, operation, &held) {
        return result;
    }
    super::super::choose::lower(
        lowering,
        scope,
        operation,
        &super::super::choose::Choice {
            player,
            objects,
            count,
            constraints,
        },
    )?;
    super::super::card_sets::chose_from(scope, objects, count);
    if let Some(result) = scope.result
        && matches!(player, ir::PlayerRef::AbilityController)
        && own_pile(objects)
    {
        scope.own_pile_choices.insert(result);
    }
    Ok(())
}

/// The controller's own graveyard or hand.
fn own_pile(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard | ir::EventZone::Hand,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            kind: ir::ObjectKind::Card,
            ..
        }
    )
}

#[cfg(test)]
mod any_player_payment_tests {
    use super::*;
    use crate::oracle_node::{CompilePath, bindings::Bindings};

    fn input() -> serde_json::Value {
        serde_json::json!({"instructions":[{"kind":"Effect","args":{
            "result":0,"operation":{"kind":"AnyPlayerMayPay","args":{
                "players":{"kind":"All"},
                "mana":[{"kind":"Term","args":{"family":"ManaSymbol","form":"ManaCostGeneric","operands":[{"kind":"Integer","args":3}]}}],
                "paid":[{"kind":"Program","args":{"instructions":[]}}],
                "unpaid":[{"kind":"Program","args":{"instructions":[{"kind":"Effect","args":{
                    "result":1,"operation":{"kind":"Sacrifice","args":{
                        "players":{"kind":"One","args":{"kind":"AbilityController"}},
                        "objects":{"kind":"One","args":{"kind":"Source"}},"choose":null
                    }}
                }}]}}]
            }}
        }}]})
    }

    fn lower(value: serde_json::Value) -> Result<Scope, ()> {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: bindings::Resolution::Triggered,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        super::super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)
            .map_err(|_| ())?;
        Ok(scope)
    }

    #[test]
    fn any_player_payment_preserves_cost_and_declined_program() {
        let scope = lower(input()).unwrap();
        let payment = scope.payment.unwrap();
        assert_eq!(payment.payer, crate::TriggerPlayer::AnyPlayer);
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
        if let crate::ResolutionPaymentCostSpec::Fixed(cost) = payment.cost {
            assert_eq!(cost.symbols, vec![crate::ManaSymbol::Generic(3)]);
        } else {
            panic!("expected fixed mana");
        }
        let program = scope
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution);
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                ..
            }
        )));
    }

    #[test]
    fn any_player_payment_rejects_other_actors_costs_and_branches() {
        for (path, value) in [
            (
                "/instructions/0/args/operation/args/players",
                serde_json::json!({"kind":"OpponentsOf","args":{"kind":"AbilityController"}}),
            ),
            (
                "/instructions/0/args/operation/args/mana/0/args/operands/0/args",
                serde_json::json!(0),
            ),
            (
                "/instructions/0/args/operation/args/unpaid/0/args/instructions/0/args/operation/args/objects",
                serde_json::json!({"kind":"One","args":{"kind":"EventSubject"}}),
            ),
        ] {
            let mut ast = input();
            *ast.pointer_mut(path).unwrap() = value;
            assert!(lower(ast).is_err(), "accepted {path}");
        }
    }

    #[test]
    fn any_player_payment_normal_compile_and_catalog() {
        let source = crate::oracle_node::tests::probe_source(
            "Enchantment",
            "At the beginning of your upkeep, sacrifice this enchantment unless any player pays {3}.",
        );
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let payment = ability
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .resolution_payment
            .as_ref()
            .unwrap();
        assert_eq!(payment.payer, crate::TriggerPlayer::AnyPlayer);
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
