//! Lower a target pump with an optional Equipment choice for a matching subtype.
use oracle_ir_grammar::model::{ir, mtg_types::SubType};

use super::{Lowered, first_target, single_operation, single_target};
use crate::{
    EffectDuration, EffectSpec,
    ability_spec::{one, spell_effects},
};

pub(super) fn lower(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use ir::{Condition, Instruction, ObjectFilter, ObjectRef, Operation};
    let target = single_target(announcement)?;
    let predicate = super::spell_program::creature_filter(target)?;
    let (untap, instructions) = match body.instructions.as_slice() {
        [
            Instruction::Effect {
                operation:
                    Operation::SetTapped {
                        objects,
                        tapped: false,
                    },
                ..
            },
            tail @ ..,
        ] if first_target(objects) => (true, tail),
        rest => (false, rest),
    };
    let [
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(affected),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object:
                        ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        },
                    filter: ObjectFilter::Subtype(subtype),
                },
            then,
            otherwise,
        },
    ] = instructions
    else {
        return None;
    };
    if !first_target(affected) || !otherwise.instructions.is_empty() || !optional_attach(then) {
        return None;
    }
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let subtype = super::tokens::creature_subtype(subtype)?.to_owned();
    Some((
        spell_effects(
            vec![one(predicate)],
            vec![EffectSpec::TargetPumpThenOptionalEquipment {
                power: *power,
                toughness: *toughness,
                subtype,
                untap,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.target_pump_then_optional_equipment",
        "attachment.optional_controlled_equipment_to_target_subtype",
    ))
}

fn optional_attach(program: &ir::Program) -> bool {
    use ir::{
        Instruction, ObjectFilter as Filter, ObjectKind, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet,
    };
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = program.instructions.as_slice()
    else {
        return false;
    };
    let Some(Operation::AttachChosen {
        actor: PlayerSet::One(AbilityController),
        attachments:
            ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ObjectKind::Permanent,
                filter: Filter::AllOf(filters),
            },
        count: ir::Count::Exactly(ir::Expr::Constant(1)),
        hosts,
    }) = single_operation(body)
    else {
        return false;
    };
    let equipment = |filter: &Filter| matches!(filter, Filter::Subtype(SubType::Equipment));
    let controlled = |filter: &Filter| {
        matches!(
            filter,
            Filter::ControlledBy(PlayerSet::One(AbilityController))
        )
    };
    first_target(hosts)
        && matches!(filters.as_slice(), [a, b] if equipment(a) && controlled(b) || equipment(b) && controlled(a))
}
