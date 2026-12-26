//! Rule 400.7 tracks the Aura separately from its former host. Both
//! the graveyard condition and the optional move must name that successor.
use super::{NodeBody, NodeTrigger, context::Lowering};
use ir::{
    Condition, DistinctProperty, EntryController, EventZone, Instruction, ObjectFilter, ObjectRef,
    ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One,
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

/// The land that the card enchants: any land, or a land of one basic type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EnchantedLand {
    Any,
    Basic(&'static str),
}

pub(super) fn enchanted_land(abilities: &[ir::Ability]) -> Option<EnchantedLand> {
    abilities.iter().find_map(|ability| {
        let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
            ability.as_ref()
        } else {
            ability
        };
        let ir::Ability::Enchant {
            hosts: ir::EnchantHosts::Permanents(hosts),
        } = ability
        else {
            return None;
        };
        if matches!(hosts, ObjectFilter::CardType(CardType::Land)) {
            return Some(EnchantedLand::Any);
        }
        let ObjectFilter::Subtype(kind) = hosts else {
            return None;
        };
        super::vocabulary::basic_land_type_name(kind).map(EnchantedLand::Basic)
    })
}

pub(crate) fn aura_after_host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AuraAfterEnchantedLeft { aura, host }
        if matches!(aura.as_ref(), ir::ObjectRef::Source)
            && matches!(host.as_ref(), ir::ObjectRef::EventSubject))
}

/// A delayed trigger whose one instruction moves the Aura that its host left.
pub(super) fn returns_after_host(instruction: &Instruction) -> bool {
    matches!(instruction, Instruction::Effect {
        operation: Operation::CreateDelayedTrigger { body, .. }, ..
    } if matches!(body.instructions.as_slice(), [Instruction::Effect {
        operation: Operation::Move { objects: ObjectSet::One(aura), .. }, ..
    }] if aura_after_host(aura)))
}

#[derive(PartialEq, Eq)]
pub(crate) enum Return {
    Hand,
    SharedType,
}

pub(crate) fn optional(body: &ir::Program) -> Option<Return> {
    let [
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: aura,
                    filter:
                        ObjectFilter::InZone(ir::ZoneScope::Players {
                            zone: EventZone::Graveyard,
                            players: One(AbilityController),
                        }),
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };

    let [
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::One(source),
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty()
        || !aura_after_host(aura)
        || !aura_after_host(source)
        || !qualifiers.is_empty()
    {
        return None;
    }
    match destination {
        ir::MovementDestination::OwnersHand(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            Some(Return::Hand)
        }
        ir::MovementDestination::Battlefield {
            controller: EntryController::Player(AbilityController),
            arrival,
        } if shared_type(arrival) => Some(Return::SharedType),
        ir::MovementDestination::Battlefield { .. }
        | ir::MovementDestination::Exile { .. }
        | ir::MovementDestination::Library { .. }
        | ir::MovementDestination::OwnersHand(_)
        | ir::MovementDestination::Hand { .. }
        | ir::MovementDestination::OwnersGraveyard(_)
        | ir::MovementDestination::CommandZone(_)
        | ir::MovementDestination::Ante(_)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => None,
    }
}

fn shared_type(arrival: &ir::BattlefieldArrival) -> bool {
    use ir::ObjectFilter::{CardType as Type, Shares};
    let [ir::BattlefieldState::AttachedToChosen(ObjectFilter::AllOf(filters))] =
        arrival.states.as_slice()
    else {
        return false;
    };
    let same_type = |filter: &ObjectFilter| {
        matches!(
            filter,
            Shares {
                property: DistinctProperty::CreatureTypes,
                with: ObjectRef::EventSubject,
            }
        )
    };
    arrival.controller.is_none()
        && !arrival.tapped
        && arrival.counters.is_empty()
        && matches!(filters.as_slice(),
            [Type(CardType::Creature), sharing] | [sharing, Type(CardType::Creature)] if same_type(sharing))
}

pub(super) fn lower(
    lowering: &Lowering,
    trigger: &mut NodeTrigger,
    body: &ir::Program,
) -> Option<NodeBody> {
    use crate::{AbilityZone, PermanentType, TriggerEventKind};
    let spec = &mut trigger.spec;
    if spec.event != TriggerEventKind::ZoneChange
        || spec.from_zone != Some(AbilityZone::Battlefield)
        || spec.to_zone != Some(AbilityZone::Graveyard)
    {
        return None;
    }
    let program = match (lowering.host_type()?, optional(body)?) {
        (PermanentType::Land, Return::Hand) => {
            spec.object_filter = Some(match lowering.enchanted_land? {
                EnchantedLand::Any => {
                    crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land])
                }
                EnchantedLand::Basic(kind) => {
                    crate::TargetSpecPredicate::PermanentSubtype(kind.to_owned())
                }
            });
            trigger.optional_resolution = true;
            trigger.captures = Some(vec![crate::TriggerCapture::SourceZoneChangeSuccessor]);
            vizier_content_magic::attached_source_return::program(true)
        }
        (PermanentType::Creature, Return::SharedType) => {
            spec.zone_change_reason = crate::ZoneChangeReasonFilter::DiesOrExiled;
            vizier_content_magic::attached_shared_type_return::program()
        }
        _ => return None,
    };
    Some(NodeBody::from_program(program))
}
