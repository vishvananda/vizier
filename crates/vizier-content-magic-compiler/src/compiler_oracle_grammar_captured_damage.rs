//! Targets bound to the player and total of a specific damage observation.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{
    Lowered, aura, first_target, payment, single_operation, single_target, target_domain, tokens,
    transform::source_convert, unannounced,
};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let ir::EventSpec::Damage(ir::DamageEvent {
        source_kind: ir::ObjectKind::Permanent,
        sources,
        recipients: ir::DamageRecipients::Players(ir::PlayerSet::All),
        kind,
        grouping,
        subject: ir::DamageSubject::Source,
    }) = event
    else {
        return None;
    };

    match (kind, grouping, sources) {
        (
            ir::DamageKind::Any,
            ir::DamageGrouping::SourceRecipient,
            ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(host)),
        ) if matches!(host.as_ref(), ir::ObjectRef::Source)
            && aura_host.is_some_and(aura::Host::creature) =>
        {
            attached_bounce(single_target(announcement)?, single_operation(body)?)
        }
        (
            ir::DamageKind::Combat,
            ir::DamageGrouping::Recipient,
            ir::ObjectFilter::AllOf(filters),
        ) if controller_creature_tokens(filters) => token_combat_damage(announcement, body),
        _ => None,
    }
}

fn attached_bounce(target: &ir::TargetSpec, operation: &ir::Operation) -> Option<Lowered> {
    let ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = operation
    else {
        return None;
    };
    let ir::ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    (target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) && filters.len() == 2
        && filters
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EventSubject))
            )
        })
        && first_target(objects)
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty())
    .then(|| {
        crate::compiler_triggers::attached_damage_bounce::return_creature(
            crate::TargetSpecPredicate::CapturedDamageRecipientCreature,
        )
    })
}

fn controller_creature_tokens(filters: &[ir::ObjectFilter]) -> bool {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    filters.len() == 3
        && filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::CardType(CardType::Creature)))
        && filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::Token))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
}

fn token_combat_damage(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    if unannounced(announcement) {
        return matches!(
            single_operation(body)?,
            ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(1),
            }
        )
        .then(crate::compiler_token_damage::draw);
    }
    if !graveyard_target(single_target(announcement)?) {
        return None;
    }
    let [ir::Instruction::Effect { result, operation }, followup @ ..] =
        body.instructions.as_slice()
    else {
        return None;
    };
    let ir::Operation::Move {
        objects,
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
    if !first_target(objects)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    if followup.is_empty() {
        return Some(crate::compiler_token_damage::exile_graveyard_spell());
    }
    copy_exile_cast_and_convert(result, followup)
        .then(crate::compiler_token_damage::copy_cast_then_convert)
}

fn graveyard_target(target: &ir::TargetSpec) -> bool {
    use ir::{
        Comparison, EventZone, Expr, NumberTest, ObjectFilter, PlayerRef, PlayerSet, Property,
        ZoneScope,
    };
    let ObjectFilter::AllOf(filters) = &target.filter else {
        return false;
    };
    target_domain(target, &ir::ObjectKind::Card, EventZone::Graveyard)
        && filters.len() == 3
        && filters.iter().any(|filter| matches!(
            filter, ObjectFilter::AnyOf(types)
                if matches!(types.as_slice(),
                    [ObjectFilter::CardType(CardType::Instant), ObjectFilter::CardType(CardType::Sorcery)]
                    | [ObjectFilter::CardType(CardType::Sorcery), ObjectFilter::CardType(CardType::Instant)])
        ))
        && filters.iter().any(|filter| matches!(
            filter,
            ObjectFilter::InZone(ZoneScope::Players {
                zone: EventZone::Graveyard,
                players: PlayerSet::One(PlayerRef::EventSubject),
            })
        ))
        && filters.iter().any(|filter| matches!(
            filter,
            ObjectFilter::Property {
                property: Property::ManaValue,
                test: NumberTest::Compare { comparison: Comparison::Equal, value: Expr::EventAmount },
            }
        ))
}

fn copy_exile_cast_and_convert(exiled: &ir::ResultId, followup: &[ir::Instruction]) -> bool {
    use ir::{
        Expr::Constant, ObjectRef, ObjectSet, Operation, PlayerRef::AbilityController,
        PlayerSet::One,
    };

    let [
        ir::Instruction::Effect {
            result: copy,
            operation:
                Operation::CopyCards {
                    actor: One(AbilityController),
                    objects:
                        ObjectSet::One(ObjectRef::Result {
                            result,
                            phase: ir::ObjectPhase::After,
                            index: 0,
                        }),
                    times: Constant(1),
                },
        },
        payment_steps @ ..,
    ] = followup
    else {
        return false;
    };
    let Some((AbilityController, cost, crate::ResolutionPaymentOutcome::Paid, paid)) =
        payment::optional_payment(payment_steps)
    else {
        return false;
    };
    result.0 == exiled.0
        && matches!(
            controller_action_cost(cost),
            Some(Operation::PlayCards {
                actor: One(AbilityController),
                action: ir::CardPlayAction::CastSpell,
                cards: ObjectSet::Copies(copies),
                count: ir::Count::Exactly(Constant(1)),
                terms,
                group: None,
            }) if copies.0 == copy.0
                && matches!(super::player_access::plain_play_cost(terms), Some(ir::PlayCost::Free))
        )
        && single_operation(paid).is_some_and(source_convert)
}

pub(super) fn convert_on_spell_parity(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Expr::Constant, ObjectFilter, PlayerRef::AbilityController, PlayerSet::One};

    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: One(AbilityController),
        spells:
            ObjectFilter::Property {
                property: ir::Property::ManaValue,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::SameParity,
                        value: Constant(parity @ (0 | 1)),
                    },
            },
    } = event
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let (AbilityController, cost, crate::ResolutionPaymentOutcome::Paid, paid) =
        payment::payment_branch(&body.instructions, false)?
    else {
        return None;
    };
    if !controller_action_cost(cost).is_some_and(source_convert) {
        return None;
    }
    let crate::EffectSpec::CreateToken { token, .. } =
        tokens::one_defined_creature(single_operation(paid)?)?
    else {
        return None;
    };
    Some(crate::compiler_convert_trigger::parity_token(
        *parity == 1,
        token,
    ))
}

fn controller_action_cost(cost: &ir::Cost) -> Option<&ir::Operation> {
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    single_operation(body)
}
