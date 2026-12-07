//! Triggered mana production tied to the observed tap event.

use oracle_ir_grammar::model::{
    ir::{self, ManaColor::Blue},
    mtg_types::{CardType, SubType, SuperType},
};

use crate::{ability_spec, compiler_land_subtypes};

use super::{Lowered, aura::Host, mana, single_operation, target_move, unannounced};

pub(super) fn lower(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    host: Option<Host>,
) -> Option<Lowered> {
    use ir::{
        EventSpec, ManaProduction, ObjectEvent, ObjectFilter, ObjectRef, PlayerRef, PlayerSet,
    };

    let ir::Operation::AddMana {
        players: PlayerSet::One(player),
        mana: production,
        restriction: None,
    } = operation
    else {
        return None;
    };
    match (event, player, production) {
        (
            EventSpec::Player {
                event: ir::PlayerEvent::TapsForMana,
                players: PlayerSet::All,
                objects: Some(ObjectFilter::CardType(CardType::Land)),
            },
            PlayerRef::EventSubject,
            ManaProduction::SameTypeAsProduced,
        ) => Some((
            ability_spec::land_add_produced_mana(1),
            "trigger.land_tapped_for_mana_add_produced_kind",
            "trigger.global_land_mana_ability",
        )),
        (
            EventSpec::Object {
                event: ObjectEvent::TappedForMana,
                objects,
            },
            PlayerRef::ControllerOf(object),
            production,
        ) if matches!(object.as_ref(), ObjectRef::EventSubject) => {
            fixed_tap(objects, production, host)
        }
        _ => None,
    }
}

fn fixed_tap(
    objects: &ir::ObjectFilter,
    production: &ir::ManaProduction,
    host: Option<Host>,
) -> Option<Lowered> {
    let color = mana::fixed_mana_unit(production)?;
    match objects {
        ir::ObjectFilter::Subtype(kind) => {
            let subtype = target_move::permanent_subtype_label(kind)?;
            compiler_land_subtypes::is_land_subtype(subtype).then(|| {
                (
                    ability_spec::land_subtype_add_mana(subtype, color, 1),
                    "trigger.land_subtype_tapped_for_mana_add",
                    "trigger.land_subtype_mana_ability",
                )
            })
        }
        ir::ObjectFilter::SameObject(object)
            if host.is_some_and(Host::land) && super::attachment_damage::attached(object) =>
        {
            Some((
                ability_spec::attached_land_add_mana(color, 1),
                "trigger.attached_land_tapped_for_mana_add",
                "trigger.attached_land_mana_ability",
            ))
        }
        _ => None,
    }
}

pub(super) fn conditional_snow_bonus(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    program: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Condition, EventSpec, Expr::Constant, Instruction, ManaProduction, ObjectEvent,
        ObjectFilter, ObjectRef::EventSubject,
    };
    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Object {
                event: ObjectEvent::TappedForMana,
                objects: ObjectFilter::Subtype(SubType::Island),
            }
        )
    {
        return None;
    }
    let [
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: EventSubject,
                    filter: ObjectFilter::Supertype(SuperType::Snow),
                },
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        optional_reward(otherwise)?,
        ManaProduction::Amount {
            color: Blue,
            amount: Constant(1)
        }
    ) {
        return None;
    }
    let ManaProduction::ChooseOne(amounts) = optional_reward(then)? else {
        return None;
    };
    matches!(
        amounts.as_slice(),
        [
            ManaProduction::Amount {
                color: Blue,
                amount: Constant(1)
            },
            ManaProduction::Amount {
                color: Blue,
                amount: Constant(2)
            },
        ]
    )
    .then(crate::compiler_triggers::snow_mana::restricted_island_bonus)
}

fn optional_reward(program: &ir::Program) -> Option<&ir::ManaProduction> {
    use ir::{
        Instruction, ManaPurpose, ManaUse, ObjectRef::EventSubject, Operation, PlayerRef, PlayerSet,
    };
    let [
        Instruction::Optional {
            decider: PlayerRef::ControllerOf(decider),
            body,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let Operation::AddMana {
        players: PlayerSet::One(PlayerRef::ControllerOf(player)),
        mana,
        restriction: Some(ManaUse::Purpose(ManaPurpose::CumulativeUpkeep)),
    } = single_operation(body)?
    else {
        return None;
    };
    (matches!(decider.as_ref(), EventSubject) && matches!(player.as_ref(), EventSubject))
        .then_some(mana)
}
