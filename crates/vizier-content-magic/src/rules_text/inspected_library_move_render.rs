//! Render choices and zone moves over an observed library window.

use vizier_rules::{
    ActionKind, CaptureKind, Operation, QueryKind, Register, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, RegionCardType,
    bound_inspection_filter::{InspectionFilter, InspectionPredicate, SimpleInspectionFilter},
    bound_library_inspection::{self, InspectedSelection},
    bound_library_move::{self, Destination},
    bound_library_remainder::{self, OrderedDestination},
};

use super::{
    fragments::{TokenBuilder, number},
    misc_render::resolution_program,
    private_inspection_render::{append_prefix, append_suffix, target_possessive},
    token::{NumberStyle, RulesTextErrorKind, RulesTextToken},
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("inspected library movement");
    let program = resolution_program(catalog, ability)?;
    let (target, viewer) = match program.parameters.as_slice() {
        [viewer] => (None, *viewer),
        [target, viewer] if target.value_type == ValueType::Target => (Some(*target), *viewer),
        _ => return Err(invalid()),
    };
    if viewer.value_type != ValueType::Player {
        return Err(invalid());
    }
    let operations = match program.operations.as_slice() {
        [Operation::Capture { value, capture_tag }, rest @ ..]
            if *value == viewer
                && program.captures.iter().any(|capture| {
                    capture.tag == *capture_tag && capture.kind == CaptureKind::ControllerAtCreation
                }) =>
        {
            rest
        }
        operations => operations,
    };
    let (owner, possessive, operations) = match (target, operations) {
        (
            Some(target),
            [
                Operation::ValidateTarget {
                    target: validated,
                    target_spec: 1,
                },
                Operation::Query {
                    out,
                    kind: QueryKind::TargetController,
                    inputs,
                },
                rest @ ..,
            ],
        ) if *validated == target && inputs.as_slice() == [target] => {
            (*out, target_possessive(ability)?, rest)
        }
        (None, operations) if ability.targets.is_empty() => (viewer, "your", operations),
        _ => return Err(invalid()),
    };
    let (choice, moves) = if let Some(order) = bound_library_remainder::decode(program) {
        (
            order.selection,
            Moves::Split(
                order.first,
                order.reveal,
                Remainder::Ordered(order.destination),
            ),
        )
    } else {
        decode(operations, viewer, owner).ok_or_else(invalid)?
    };
    // The text of a computed count is not part of the program.
    if choice.computed.is_some() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    let verb = append_prefix(&mut output, catalog, face, ability)?;
    output.text(verb);
    output.text(" at the top ");
    if choice.inspected_count == 1 {
        output.text("card");
    } else {
        output.token(number(i64::from(choice.inspected_count), NumberStyle::Word));
        output.text(" cards");
    }
    output.text(" of ");
    output.text(possessive);
    output.text(" library. ");
    match moves {
        Moves::Optional(destination) => {
            output.text("You may ");
            movement(
                &mut output,
                true,
                |output| output.text("that card"),
                destination,
            );
        }
        Moves::Split(selected, reveal, remainder) => {
            selected_movement(&mut output, &choice, selected, reveal);
            output.text(" ");
            match remainder {
                Remainder::Move(destination) => movement(
                    &mut output,
                    false,
                    |output| output.text("the rest"),
                    destination,
                ),
                Remainder::Ordered(OrderedDestination::Graveyard) => {
                    output.text("Put the rest into your graveyard in any order.");
                }
                Remainder::Ordered(OrderedDestination::Library { bottom })
                | Remainder::RandomPlacement { bottom } => {
                    output.text(if bottom {
                        "Put the rest on the bottom of "
                    } else {
                        "Put the rest on top of "
                    });
                    output.text(possessive);
                    output.text(if matches!(remainder, Remainder::RandomPlacement { .. }) {
                        " library in a random order."
                    } else {
                        " library in any order."
                    });
                }
            }
        }
    }
    append_suffix(&mut output, catalog, face, ability);
    Ok(output.finish())
}

enum Moves {
    Optional(Destination),
    Split(Destination, bool, Remainder),
}

enum Remainder {
    Move(Destination),
    Ordered(OrderedDestination),
    RandomPlacement { bottom: bool },
}

fn decode(
    operations: &[Operation],
    viewer: Register,
    owner: Register,
) -> Option<(InspectedSelection, Moves)> {
    let inspection = bound_library_inspection::decode_prefix(operations, viewer, owner)?;
    let (reveal, effects) =
        bound_library_inspection::reveal(inspection.effects, inspection.selected);
    let [movement, tail @ ..] = effects else {
        return None;
    };
    let selection = inspection.selection;
    let domain = inspection.domain;
    let destination =
        bound_library_move::decode(movement, viewer, inspection.selected, selection.maximum)?;
    if selection.battlefield_eligibility && !matches!(destination, Destination::Battlefield { .. })
    {
        return None;
    }
    let instructions = match tail {
        [Operation::Return]
            if !reveal && selection.inspected_count == 1 && selection.maximum == 1 =>
        {
            Moves::Optional(destination)
        }
        [
            Operation::Select {
                out: remaining,
                selector: SelectorKind::ObjectsInSetInRegion,
                inputs,
                maximum,
            },
            effects @ ..,
            Operation::Return,
        ] if inputs.as_slice() == [domain.objects, domain.region]
            && *maximum == selection.inspected_count =>
        {
            Moves::Split(
                destination,
                reveal,
                decode_remainder(effects, viewer, owner, *remaining, *maximum)?,
            )
        }
        _ => return None,
    };

    Some((selection, instructions))
}

fn decode_remainder(
    operations: &[Operation],
    viewer: Register,
    owner: Register,
    remaining: Register,
    bound: u16,
) -> Option<Remainder> {
    match operations {
        [movement] => {
            bound_library_move::decode(movement, viewer, remaining, bound).map(Remainder::Move)
        }
        [
            Operation::ConstBool {
                out: edge,
                value: bottom,
            },
            Operation::ConstBool {
                out: random,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderLibraryObjects,
                inputs,
                continuation_slot: None,
                item_bound,
            },
        ] if *item_bound == bound && inputs.as_slice() == [owner, remaining, *edge, *random] => {
            Some(Remainder::RandomPlacement { bottom: *bottom })
        }
        _ => None,
    }
}

fn selected_movement(
    output: &mut TokenBuilder,
    choice: &InspectedSelection,
    destination: Destination,
    reveal: bool,
) {
    let objects = |output: &mut TokenBuilder| {
        if !choice.require_count && choice.maximum > 1 {
            output.text("up to ");
        }
        output.token(number(i64::from(choice.maximum), NumberStyle::Word));
        if choice.filter.0.is_empty() {
            output.text(" of those cards");
        } else {
            description(output, &choice.filter, choice.maximum > 1);
            output.text(" from among them");
        }
    };
    if reveal {
        output.text("You may reveal ");
        objects(output);
        output.text(" and ");
        movement(
            output,
            true,
            |output| output.text("the revealed cards"),
            destination,
        );
    } else {
        if !choice.require_count {
            output.text("You may ");
        }
        movement(output, !choice.require_count, objects, destination);
    }
}

fn description(output: &mut TokenBuilder, filter: &InspectionFilter, plural: bool) {
    if let Some(simple) = filter.simple() {
        simple_description(output, simple, plural);
    } else {
        output.text(if plural {
            " cards that are "
        } else {
            " card that is "
        });
        predicates(output, filter, false);
    }
}

fn predicates(output: &mut TokenBuilder, filter: &InspectionFilter, in_alternative: bool) {
    let group = in_alternative && filter.0.len() > 1;
    if group {
        output.text("(");
    }
    for (index, term) in filter.0.iter().enumerate() {
        if index > 0 {
            output.text(" and ");
        }
        match term {
            InspectionPredicate::CardTypes { mask, exclude } => {
                let names = type_names(*mask);
                if *exclude {
                    output.text("neither ");
                    output.text(names.join(" nor "));
                } else {
                    let group = names.len() > 1 && filter.0.len() > 1;
                    if group {
                        output.text("(");
                    }
                    output.text(names.join(" or "));
                    if group {
                        output.text(")");
                    }
                }
            }
            InspectionPredicate::Subtype(name) => output.text(name.as_str()),
            InspectionPredicate::Supertype(kind) => {
                output.text(kind.oracle_name().to_ascii_lowercase());
            }
            InspectionPredicate::Color(color) => {
                use crate::ManaColor;
                output.text(match color {
                    ManaColor::White => "white",
                    ManaColor::Blue => "blue",
                    ManaColor::Black => "black",
                    ManaColor::Red => "red",
                    ManaColor::Green => "green",
                    ManaColor::Colorless => "colorless",
                });
            }
            InspectionPredicate::MaximumManaValue(value) => {
                output.text(format!("of mana value {value} or less"));
            }
            InspectionPredicate::Power(comparison, bound) => {
                output.text(format!(
                    "of power {}",
                    power_comparison(*comparison, *bound)
                ));
            }
            InspectionPredicate::CardProperty(property) => match property {
                vizier_rules::CardProperty::DoubleFaced => output.text("double-faced"),
                vizier_rules::CardProperty::WasKicked => output.text("kicked"),
                vizier_rules::CardProperty::ManaCostContainsX => {
                    output.text("printed with ");
                    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Variable));
                    output.text(" in the mana cost");
                }
                vizier_rules::CardProperty::Transformed => output.text("transformed"),
                vizier_rules::CardProperty::ManaCostContainsHybrid => {
                    output.text("printed with hybrid mana in the mana cost");
                }
                vizier_rules::CardProperty::ManaCostContainsPhyrexian => {
                    output.text("printed with Phyrexian mana in the mana cost");
                }
            },
            InspectionPredicate::Any(arms) => {
                let group = filter.0.len() > 1;
                if group {
                    output.text("(");
                }
                for (arm, branch) in arms.iter().enumerate() {
                    if arm > 0 {
                        output.text(" or ");
                    }
                    predicates(output, branch, true);
                }
                if group {
                    output.text(")");
                }
            }
        }
    }
    if group {
        output.text(")");
    }
}

fn type_names(mask: u8) -> Vec<String> {
    RegionCardType::ALL
        .into_iter()
        .filter(|kind| mask & kind.runtime_bit() != 0)
        .map(|kind| kind.oracle_name().to_ascii_lowercase())
        .collect()
}

fn simple_description(output: &mut TokenBuilder, filter: SimpleInspectionFilter, plural: bool) {
    for (mask, negative) in [(filter.excluded_types, true), (filter.types, false)] {
        let types = type_names(mask);
        if !types.is_empty() {
            if negative {
                output.text(" non");
                output.text(types.join(" non"));
            } else {
                output.text(" ");
                output.text(types.join(" or "));
            }
        }
    }
    output.text(if plural { " cards" } else { " card" });
    if let Some(value) = filter.maximum_mana_value {
        output.text(format!(" with mana value {value} or less"));
    }
    if let Some((comparison, bound)) = filter.power {
        output.text(format!(
            " with power {}",
            power_comparison(comparison, bound)
        ));
    }
}

fn power_comparison(comparison: vizier_rules::IntegerComparison, bound: i64) -> String {
    use vizier_rules::IntegerComparison;
    match comparison {
        IntegerComparison::Equal => bound.to_string(),
        IntegerComparison::NotEqual => format!("other than {bound}"),
        IntegerComparison::LessThan => format!("less than {bound}"),
        IntegerComparison::LessThanOrEqual => format!("{bound} or less"),
        IntegerComparison::GreaterThan => format!("greater than {bound}"),
        IntegerComparison::GreaterThanOrEqual => format!("{bound} or greater"),
    }
}

fn movement(
    output: &mut TokenBuilder,
    optional: bool,
    objects: impl FnOnce(&mut TokenBuilder),
    destination: Destination,
) {
    match destination {
        Destination::OwnersGraveyard | Destination::OwnersHand => {
            output.text(if optional { "put " } else { "Put " });
            objects(output);
            output.text(if optional {
                " into its owner's "
            } else {
                " into their owners' "
            });
            output.text(if destination == Destination::OwnersHand {
                "hand."
            } else {
                "graveyard."
            });
        }
        Destination::Exile => {
            output.text(if optional { "exile " } else { "Exile " });
            objects(output);
            output.text(".");
        }
        Destination::Battlefield { tapped } => {
            output.text(if optional { "put " } else { "Put " });
            objects(output);
            output.text(if tapped {
                " onto the battlefield tapped."
            } else {
                " onto the battlefield."
            });
        }
    }
}
