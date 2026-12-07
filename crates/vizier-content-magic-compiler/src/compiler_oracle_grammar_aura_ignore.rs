//! The attached controller's special action to ignore one Aura's restrictions.

use oracle_ir_grammar::model::ir;

use super::{Host, Lowered};

pub(in super::super) fn pay_to_ignore(ability: &ir::Ability, host: Host) -> Option<Lowered> {
    let ir::Ability::PayToIgnore {
        subjects: ir::EffectSubjects::Objects(ir::ObjectSet::One(subject)),
        rules,
        payer: Some(payer),
        cost,
        until: ir::Duration::EndOfTurn,
    } = super::super::lowering::without_presentation(ability)
    else {
        return None;
    };
    if !attached(subject) || !attached_controller(payer) || !lock_rules(rules) {
        return None;
    }
    Some(
        crate::compiler_static_attached_permanent_restrictions::lock(
            host.restriction_selector()?,
            Some(sacrifices(&cost.parts)?),
        ),
    )
}

fn lock_rules(rules: &ir::Operand) -> bool {
    let ir::Operand::List(rules) = rules else {
        return false;
    };
    let forms = ["CantAttack", "CantBlock", "AbilitiesCantBeActivated"];
    rules.len() == forms.len()
        && rules.iter().zip(forms).all(|(rule, expected)| {
            matches!(rule, ir::Operand::Term { family, form, operands }
                if family == "PermanentRule" && form == expected && operands.is_empty())
        })
}

fn sacrifices(parts: &[ir::CostPart]) -> Option<bool> {
    use ir::{CostPart, Count, EventZone, Expr, ObjectFilter, ObjectKind, ObjectSet, ZoneScope};
    match parts {
        [
            CostPart::Sacrifice {
                objects:
                    ObjectSet::Zone {
                        kind: ObjectKind::Permanent,
                        scope: ZoneScope::Shared(EventZone::Battlefield),
                        filter: ObjectFilter::Any,
                    },
                choose: Some(Count::Exactly(Expr::Constant(1))),
            },
        ] => Some(true),
        [
            CostPart::Move {
                selections,
                destination:
                    ir::MovementDestination::Exile {
                        visibility: ir::ExileVisibility::FaceUp,
                        arrival,
                    },
            },
        ] if arrival.counters.is_empty() && arrival.states.is_empty() => {
            let [
                ir::CostObjectSelection {
                    objects:
                        ObjectSet::Zone {
                            kind: ObjectKind::Card,
                            scope:
                                ZoneScope::Players {
                                    players: ir::PlayerSet::One(player),
                                    zone: EventZone::Graveyard,
                                },
                            filter: ObjectFilter::Any,
                        },
                    choose: Some(Count::Exactly(Expr::Constant(3))),
                },
            ] = selections.as_slice()
            else {
                return None;
            };
            attached_controller(player).then_some(false)
        }
        _ => None,
    }
}

fn attached(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

fn attached_controller(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::ControllerOf(object) if attached(object))
}
