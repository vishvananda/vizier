//! Match a source-entry instruction using the committed results of one all-player mill.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<super::Lowered> {
    let count = mill_then_enter_even_creature(event, announcement, body)?;
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![crate::EffectSpec::MillAllThenReturnEvenCreature { count }],
        ),
        "trigger.source_enters_mill_all_then_even_creature",
        "zone.mill_all_then_return_even_creature",
    ))
}

fn mill_then_enter_even_creature(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<u16> {
    if !super::unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::ZoneChange {
                from: None,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                to: ir::EventZone::Battlefield,
            }
        )
    {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Mill {
                    players: ir::PlayerSet::All,
                    amount: ir::Expr::Constant(count),
                },
            result: milled,
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseObjects {
                    player: ir::PlayerRef::AbilityController,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                    objects:
                        ir::ObjectSet::Matching {
                            filter: ir::ObjectFilter::AllOf(tests),
                            objects: receipt,
                        },
                },
            result: choice,
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects: ir::ObjectSet::Selected(selected),
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let type_test =
        |test: &ir::ObjectFilter| matches!(test, ir::ObjectFilter::CardType(CardType::Creature));
    let parity_test = |test: &ir::ObjectFilter| {
        matches!(
            test,
            ir::ObjectFilter::Property {
                property: ir::Property::ManaValue,
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::SameParity,
                    value: ir::Expr::Constant(0),
                },
            }
        )
    };
    if !matches!(constraints.as_slice(), [ir::SelectionConstraint::CanMoveTo { destination }]
        if enters_under_controller(destination))
        || !qualifiers.is_empty()
        || choice.0 == milled.0
        || choice.0 == u32::MAX
        || milled.0 == u32::MAX
        || selected.0 != choice.0
        || !enters_under_controller(destination)
        || !matches!(
            receipt.as_ref(),
            ir::ObjectSet::Transition { result, phase: ir::ObjectPhase::After }
                if result.0 == milled.0
        )
        || !matches!(tests.as_slice(), [a, b]
            if (type_test(a) && parity_test(b)) || (parity_test(a) && type_test(b)))
    {
        return None;
    }
    let count = u16::try_from(*count).ok()?;
    (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .contains(&count)
        .then_some(count)
}

fn enters_under_controller(destination: &ir::MovementDestination) -> bool {
    matches!(destination, ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
        arrival: ir::BattlefieldArrival { controller: None, tapped: false, counters, states },
    } if counters.is_empty() && states.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(ability: serde_json::Value) -> Option<u16> {
        let ir::Ability::Triggered {
            event,
            announcement,
            body,
            intervening_if,
            limits,
        } = serde_json::from_value(ability).unwrap()
        else {
            return None;
        };
        if intervening_if.is_some() || limits.per_turn.is_some() || limits.total.is_some() {
            return None;
        }
        mill_then_enter_even_creature(&event, &announcement, &body)
    }

    #[test]
    fn pinned_entry_requires_its_actual_mill_receipt_and_even_mana_value() {
        let pinned: serde_json::Value =
            serde_json::from_str(include_str!("testdata/gyruda-v240-entry-ability.json")).unwrap();
        assert_eq!(count(pinned.clone()), Some(4));
        let mut substitute = pinned.clone();
        substitute["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["objects"]["args"]
            ["objects"]["args"]["result"] = serde_json::json!(9);
        assert_eq!(count(substitute), None);
        let mut odd = pinned.clone();
        odd["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["objects"]["args"]["filter"]
            ["args"][1]["args"]["test"]["args"]["value"]["args"] = serde_json::json!(1);
        assert_eq!(count(odd), None);
        let mut different_selection = pinned;
        different_selection["args"]["body"]["instructions"][2]["args"]["operation"]["args"]["objects"]
            ["args"] = serde_json::json!(2);
        assert_eq!(count(different_selection), None);
    }
}
