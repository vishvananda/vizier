//! Cast a chosen playable creature face down with a successor-bound reveal replacement.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{Lowered, payment, single_operation, unannounced, unrestricted_activation};

use ir::{
    CostPart, Count, DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject,
    Duration, EventZone, Expr::Constant, Instruction, KeywordAction, ObjectFilter, ObjectKind,
    ObjectPhase, ObjectRef, ObjectRef::EventSubject, ObjectSet, ObjectState, Operation,
    PlayerRef::AbilityController, PlayerSet::One, ReplacedObjectEvent, ReplacementEvent, ResultId,
};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(cost.parts.as_slice(), [CostPart::Mana(symbols)]
            if matches!(symbols.as_slice(), [ir::ManaSymbol::X]))
    {
        return None;
    }
    let mut limits = limits.clone();
    if !std::mem::take(&mut limits.sorcery) || !unrestricted_activation(&limits) {
        return None;
    }
    let (AbilityController, cost, crate::ResolutionPaymentOutcome::Paid, branch) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        CostPart::PlayerAction {
            player: AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let card = selected_creature(body)?;
    let [
        Instruction::Effect {
            result: cast_receipt,
            operation: play,
        },
        Instruction::Effect {
            operation: replacement,
            ..
        },
    ] = branch.instructions.as_slice()
    else {
        return None;
    };
    (casts_selected_creature(play, card) && reveals_cast_permanent(replacement, cast_receipt))
        .then(crate::compiler_face_down_cast::face_down_cast)
}

fn selected_creature(body: &ir::Program) -> Option<&ResultId> {
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Zone {
                            kind: ObjectKind::Card,
                            scope:
                                ir::ZoneScope::Players {
                                    players: One(AbilityController),
                                    zone: EventZone::Hand,
                                },
                            filter: ObjectFilter::AllOf(filters),
                        },
                    count: Count::AsManyAsCan(Constant(1)),
                    constraints,
                },
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let creature =
        |filter: &ObjectFilter| matches!(filter, ObjectFilter::CardType(CardType::Creature));
    let payable = |filter: &ObjectFilter| {
        matches!(
            filter,
            ObjectFilter::ManaCostPayableWith(ir::ManaOccurrence::SpentOnX)
        )
    };
    (constraints.is_empty()
        && matches!(filters.as_slice(), [first, second]
        if creature(first) && payable(second) || payable(first) && creature(second)))
    .then_some(result)
}

fn casts_selected_creature(operation: &Operation, selected: &ResultId) -> bool {
    let Operation::PlayCards {
        actor: One(AbilityController),
        action: ir::CardPlayAction::CastSpell,
        cards:
            ObjectSet::One(ObjectRef::Result {
                result,
                phase: ObjectPhase::After,
                index: 0,
            }),
        count: Count::UpTo(Constant(1)),
        terms,
        group: None,
    } = operation
    else {
        return false;
    };
    result.0 == selected.0
        && matches!(terms.as_ref(), ir::PlayTerms {
        limit: None, during: None, cost: ir::PlayCost::Free, spend_as: None,
        into_exile: false, condition: None, effects, flash: false, may_look: false,
        then: None, cast_filter: None,
        face_down: Some(ir::FaceDownAs {
            power: Constant(2),
            toughness: Constant(2),
            creature_type: None,
            artifact: false,
        }),
    } if effects.is_empty())
}

fn reveals_cast_permanent(operation: &Operation, cast: &ResultId) -> bool {
    let Operation::CreateReplacement {
        event: ReplacementEvent::Either(events),
        limit: ir::ReplacementLimit::UntilExpired,
        duration:
            Duration::WhileCastPermanentMatches {
                cast: duration_cast,
                filter: ObjectFilter::State(ObjectState::FaceDown),
            },
        body,
    } = operation
    else {
        return false;
    };
    if cast.0 != duration_cast.0
        || !matches!(
            single_operation(body),
            Some(Operation::Keyword {
                actor: One(AbilityController),
                action: KeywordAction::TurnFaceUp {
                    object: EventSubject
                },
            })
        )
    {
        return false;
    }
    let [_, _, _, _] = events.as_slice() else {
        return false;
    };
    let permanent = |filter: &ObjectFilter| {
        matches!(filter,
        ObjectFilter::SameObject(ObjectRef::PermanentFromCast(result)) if cast.0 == result.0)
    };
    let object_event = |expected| {
        events.iter().any(|event| {
            matches!(event,
        ReplacementEvent::Object { event, objects } if *event == expected && permanent(objects))
        })
    };
    object_event(ReplacedObjectEvent::AssignsCombatDamage)
        && object_event(ReplacedObjectEvent::BecomesTapped)
        && events.iter().any(|event| {
            matches!(event, ReplacementEvent::Damage(DamageEvent {
            source_kind: ObjectKind::Permanent,
            sources,
            recipients: DamageRecipients::Any,
            kind: DamageKind::Any,
            grouping: DamageGrouping::SourceRecipient,
            subject: DamageSubject::Source,
        }) if permanent(sources))
        })
        && events.iter().any(|event| {
            matches!(event, ReplacementEvent::Damage(DamageEvent {
            source_kind: ObjectKind::Any,
            sources: ObjectFilter::Any,
            recipients: DamageRecipients::Objects(recipients),
            kind: DamageKind::Any,
            grouping: DamageGrouping::SourceRecipient,
            subject: DamageSubject::Recipient,
        }) if permanent(recipients))
        })
}
