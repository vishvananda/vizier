//! Decode a shared zone selection and its cardinality independent of the consumer.
use super::{
    RulesTextToken, TermCase,
    fragments::TokenBuilder,
    object_set_decode::{Selection, card_region_members, draw_count_selection, region_card_types},
};
use vizier_rules::{
    IntegerComparison, IntegerDivisionRounding, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramKind, ProposalKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::{
    DefinitionCatalog, RegionCardType,
    card_name_filter::{self, NameFilter},
};

#[path = "ordered_player_count_render.rs"]
mod ordered;
pub(super) use ordered::render as render_ordered;
#[path = "counted_pump_render.rs"]
mod pump;
pub(super) use pump::render as render_pump;
#[path = "counted_mill_render.rs"]
mod mill;
pub(super) use mill::decode as decode_mill;
#[path = "movement_result_render.rs"]
mod movement_results;
pub(super) use movement_results::render as render_movement_results;

pub(super) struct CountedAmount(AmountTerm);

enum AmountTerm {
    Constant(u32),
    Count(Box<CountedSet>),
    Sum(Box<Self>, Box<Self>),
    Scaled(Box<Self>, u32),
    Divided(Box<Self>, u32, IntegerDivisionRounding),
    Negated(Box<Self>),
}

struct CountedSet {
    zone: CountedZone,
    names: Option<NameFilter>,
}

enum CountedZone {
    Battlefield {
        selection: Selection,
        comparison: Option<Comparison>,
        uses_target_controller: bool,
    },
    GraveyardCards(Vec<RegionCardType>),
    AllGraveyardCards {
        types: Vec<RegionCardType>,
        owned_by_controller: bool,
    },
    ExiledCards {
        types: Vec<RegionCardType>,
        owned_by_controller: bool,
    },
    HandSize,
    LibrarySize {
        target: bool,
    },
    Moved {
        selection: Selection,
        verb: &'static str,
        earlier_instruction: Option<usize>,
    },
}

struct Comparison {
    property: &'static str,
    operator: IntegerComparison,
    bound: i64,
}

#[derive(Clone, Copy)]
struct CountBindings<'a> {
    source: Option<Register>,
    controller: Register,
    target: Option<Register>,
    receipts: &'a [movement_results::Receipt],
}

pub(super) fn decode_draw(catalog: &DefinitionCatalog, program: &Program) -> Option<CountedAmount> {
    let (bindings, mut operations) = invocation(program, None)?;
    let amount = decode_standalone_proposal(
        catalog,
        &mut operations,
        bindings,
        ProposalKind::Draw,
        bindings.controller,
    )?;
    matches!(operations, [Operation::Return]).then_some(amount)
}

pub(super) fn target_damage(
    catalog: &DefinitionCatalog,
    program: &Program,
) -> Option<CountedAmount> {
    let (amount, rest) = decode_target_damage(catalog, program)?;
    matches!(rest, [Operation::Return]).then_some(amount)
}

pub(super) fn decode_target_damage<'a>(
    catalog: &DefinitionCatalog,
    program: &'a Program,
) -> Option<(CountedAmount, &'a [Operation])> {
    let (bindings, mut operations) = invocation(program, Some(ValueType::Target))?;
    let target = bindings.target?;
    let amount = decode_standalone_proposal(
        catalog,
        &mut operations,
        bindings,
        ProposalKind::Damage,
        target,
    )?;
    Some((amount, operations))
}

pub(super) fn life_gain(
    catalog: &DefinitionCatalog,
    program: &Program,
    to_target: bool,
) -> Option<CountedAmount> {
    let (bindings, mut operations) = invocation(program, Some(ValueType::Player))?;
    let recipient = if to_target {
        bindings.target?
    } else {
        bindings.controller
    };
    let amount = decode_standalone_proposal(
        catalog,
        &mut operations,
        bindings,
        ProposalKind::LifeChange,
        recipient,
    )?;
    (matches!(operations, [Operation::Return])
        && bindings.target.is_some()
            == (to_target || amount.0.any_set(CountedSet::uses_player_target)))
    .then_some(amount)
}

fn invocation(
    program: &Program,
    allowed_target: Option<ValueType>,
) -> Option<(CountBindings<'static>, &[Operation])> {
    invocation_with_parameters(program, allowed_target, &program.parameters)
}

fn invocation_with_parameters<'a>(
    program: &'a Program,
    allowed_target: Option<ValueType>,
    parameters: &[Register],
) -> Option<(CountBindings<'static>, &'a [Operation])> {
    program.captures.is_empty().then_some(())?;
    invocation_bindings(program, allowed_target, parameters)
}

fn invocation_bindings<'a>(
    program: &'a Program,
    allowed_target: Option<ValueType>,
    mut parameters: &[Register],
) -> Option<(CountBindings<'static>, &'a [Operation])> {
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) {
        return None;
    }
    let mut operations = program.operations.as_slice();
    let mut target_binding = None;
    if let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        rest @ ..,
    ] = operations
    {
        let [target_parameter, inputs @ ..] = parameters else {
            return None;
        };
        if target != target_parameter || allowed_target != Some(target.value_type) {
            return None;
        }
        target_binding = Some(*target);
        operations = rest;
        parameters = inputs;
    }
    let (source, controller) = match parameters {
        [controller] if controller.value_type == ValueType::Player => (None, *controller),
        [source, controller]
            if source.value_type == ValueType::Object
                && controller.value_type == ValueType::Player =>
        {
            (Some(*source), *controller)
        }
        _ => return None,
    };
    Some((
        CountBindings {
            source,
            controller,
            target: target_binding,
            receipts: &[],
        },
        operations,
    ))
}

fn decode_standalone_proposal(
    catalog: &DefinitionCatalog,
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
    proposal: ProposalKind,
    recipient: Register,
) -> Option<CountedAmount> {
    let amount = decode_proposal(catalog, operations, bindings, proposal, recipient)?;
    (bindings.source.is_some() == amount.0.any_set(CountedSet::excludes_source)).then_some(amount)
}

fn decode_proposal(
    catalog: &DefinitionCatalog,
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
    proposal: ProposalKind,
    recipient: Register,
) -> Option<CountedAmount> {
    decode_amount_proposal(catalog, operations, bindings, proposal, |amount, inputs| {
        inputs == [recipient, amount]
    })
}

pub(super) fn decode_token_creation(
    catalog: &DefinitionCatalog,
    program: &Program,
    observes_damaged_player: bool,
) -> Option<(CountedAmount, bool)> {
    let (definition, parameters) = program.parameters.split_first()?;
    if definition.value_type != ValueType::Definition {
        return None;
    }
    let parameters = if observes_damaged_player {
        let (observed, rest) = parameters.split_first()?;
        (observed.value_type == ValueType::Player).then_some(rest)?
    } else {
        parameters
    };
    let (bindings, mut operations) = invocation_with_parameters(program, None, parameters)?;
    let tapped = match operations {
        [Operation::ConstBool { out, value: true }, rest @ ..]
            if out.value_type == ValueType::Bool =>
        {
            operations = rest;
            Some(*out)
        }
        _ => None,
    };
    let amount = decode_amount_proposal(
        catalog,
        &mut operations,
        bindings,
        ProposalKind::CreateToken,
        |amount, inputs| match tapped {
            None => inputs == [*definition, bindings.controller, amount],
            Some(flag) => inputs == [*definition, bindings.controller, amount, flag],
        },
    )?;
    (matches!(operations, [Operation::Return])
        && bindings.source.is_some() == amount.0.any_set(CountedSet::excludes_source))
    .then_some((amount, tapped.is_some()))
}

fn decode_amount_proposal(
    catalog: &DefinitionCatalog,
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
    proposal: ProposalKind,
    matches_inputs: impl Fn(Register, &[Register]) -> bool,
) -> Option<CountedAmount> {
    let mut operands: Vec<(Register, AmountTerm)> = Vec::new();
    loop {
        let (first, rest) = operations.split_first()?;
        if let Operation::ProposeEvent { kind, inputs } = first {
            let [(amount, term)] = operands.as_slice() else {
                return None;
            };
            if *kind != proposal || !matches_inputs(*amount, inputs) || !term.any_set(|_| true) {
                return None;
            }
            *operations = rest;
            return Some(CountedAmount(operands.pop()?.1));
        }
        decode_operand(catalog, operations, bindings, &mut operands, false)?;
    }
}

fn decode_operand(
    catalog: &DefinitionCatalog,
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
    operands: &mut Vec<(Register, AmountTerm)>,
    signed: bool,
) -> Option<()> {
    if let Some((set, amount)) = movement_results::decode_count(operations, bindings) {
        operands.push((amount, AmountTerm::Count(Box::new(set))));
        return Some(());
    }
    let (first, rest) = operations.split_first()?;
    match first {
        Operation::ConstInt { out, value } if out.value_type == ValueType::Int => {
            operands.push((*out, AmountTerm::Constant(u32::try_from(*value).ok()?)));
        }
        Operation::CheckedAdd { out, left, right }
        | Operation::CheckedMultiply { out, left, right }
        | Operation::CheckedDivide {
            out,
            dividend: left,
            divisor: right,
            ..
        } => {
            let (right_reg, right_term) = operands.pop()?;
            let (left_reg, left_term) = operands.pop()?;
            if right_reg != *right || left_reg != *left || out.value_type != ValueType::Int {
                return None;
            }
            let amount = match (first, right_term) {
                (Operation::CheckedAdd { .. }, right) => {
                    AmountTerm::Sum(Box::new(left_term), Box::new(right))
                }
                (Operation::CheckedMultiply { .. }, AmountTerm::Constant(factor)) if factor > 1 => {
                    AmountTerm::Scaled(Box::new(left_term), factor)
                }
                (Operation::CheckedDivide { rounding, .. }, AmountTerm::Constant(divisor))
                    if divisor > 1 =>
                {
                    AmountTerm::Divided(Box::new(left_term), divisor, *rounding)
                }
                _ => return None,
            };
            operands.push((*out, amount));
        }
        Operation::CheckedNegate { out, input } if signed => {
            let (register, term) = operands.pop()?;
            if register != *input || out.value_type != ValueType::Int {
                return None;
            }
            operands.push((*out, AmountTerm::Negated(Box::new(term))));
        }
        _ => {
            let (set, amount) = decode_count(catalog, operations, bindings)?;
            operands.push((amount, AmountTerm::Count(Box::new(set))));
            return Some(());
        }
    }
    *operations = rest;
    Some(())
}

fn decode_count(
    catalog: &DefinitionCatalog,
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
) -> Option<(CountedSet, Register)> {
    if let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(owner),
        },
        Operation::Query {
            out,
            kind: QueryKind::RegionObjectCount,
            inputs,
        },
        rest @ ..,
    ] = *operations
        && library.value_type == ValueType::Region
        && out.value_type == ValueType::Int
        && inputs.as_slice() == [*library]
    {
        let target = Some(*owner) == bindings.target;
        if !target && *owner != bindings.controller {
            return None;
        }
        *operations = rest;
        return Some((
            CountedSet {
                zone: CountedZone::LibrarySize { target },
                names: None,
            },
            *out,
        ));
    }
    if let [
        Operation::Query {
            out,
            kind: QueryKind::PlayerHandSize,
            inputs,
        },
        rest @ ..,
    ] = *operations
        && out.value_type == ValueType::Int
        && inputs.as_slice() == [bindings.controller]
    {
        *operations = rest;
        return Some((
            CountedSet {
                zone: CountedZone::HandSize,
                names: None,
            },
            *out,
        ));
    }
    let (zone, selected) = decode_selection(operations, bindings)?;
    let (names, remaining) = card_name_filter::decode(catalog, operations)?;
    let (names, selected) = match names {
        Some((names, candidates, result)) if candidates == selected => (Some(names), result),
        Some(_) => return None,
        None => (None, selected),
    };
    let [
        Operation::Query {
            out,
            kind: QueryKind::ObjectSetSize,
            inputs,
        },
        rest @ ..,
    ] = remaining
    else {
        return None;
    };
    if out.value_type != ValueType::Int || inputs.as_slice() != [selected] {
        return None;
    }
    *operations = rest;
    Some((CountedSet { zone, names }, *out))
}

fn decode_selection(
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
) -> Option<(CountedZone, Register)> {
    match operations.first()? {
        Operation::ResolveRegion {
            kind: RegionKind::Graveyard,
            ..
        } => {
            let (types, objects) =
                card_region_members(operations, RegionKind::Graveyard, Some(bindings.controller))?;
            Some((CountedZone::GraveyardCards(types), objects))
        }
        Operation::ResolveRegion {
            kind: RegionKind::Exile,
            ..
        } => {
            let (types, objects) = card_region_members(operations, RegionKind::Exile, None)?;
            let (owned_by_controller, objects) =
                decode_ownership(operations, objects, bindings.controller)?;
            Some((
                CountedZone::ExiledCards {
                    types,
                    owned_by_controller,
                },
                objects,
            ))
        }
        Operation::Select {
            selector: SelectorKind::PlayersInTurnOrder,
            ..
        } => decode_all_graveyards(operations, bindings.controller),
        Operation::ResolveRegion {
            kind: RegionKind::Battlefield,
            ..
        } => {
            let mut controller_operations = *operations;
            if let Some(count) = battlefield_count(
                &mut controller_operations,
                bindings.controller,
                bindings.source,
                false,
            ) {
                *operations = controller_operations;
                return Some(count);
            }
            battlefield_count(operations, bindings.target?, bindings.source, true)
        }
        _ => None,
    }
}

fn decode_all_graveyards(
    operations: &mut &[Operation],
    controller: Register,
) -> Option<(CountedZone, Register)> {
    let [
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: roster,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInGraveyardsOfPlayers,
            inputs: owners,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        rest @ ..,
    ] = *operations
    else {
        return None;
    };
    if players.value_type != ValueType::PlayerSet
        || objects.value_type != ValueType::ObjectSet
        || !roster.is_empty()
        || owners.as_slice() != [*players]
    {
        return None;
    }
    let (objects, types, rest) = match rest {
        [
            Operation::ConstInt { out: mask, value },
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetByRegionCardType,
                inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            rest @ ..,
        ] => {
            if mask.value_type != ValueType::Int
                || out.value_type != ValueType::ObjectSet
                || inputs.as_slice() != [*objects, *mask]
                || *value == 0
            {
                return None;
            }
            (*out, region_card_types(u8::try_from(*value).ok()?), rest)
        }
        rest => (*objects, Vec::new(), rest),
    };
    *operations = rest;
    let (owned_by_controller, objects) = decode_ownership(operations, objects, controller)?;
    Some((
        CountedZone::AllGraveyardCards {
            types,
            owned_by_controller,
        },
        objects,
    ))
}

fn decode_ownership(
    operations: &mut &[Operation],
    objects: Register,
    controller: Register,
) -> Option<(bool, Register)> {
    let [
        Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetOwnedByPlayer,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        rest @ ..,
    ] = *operations
    else {
        return Some((false, objects));
    };
    if out.value_type != ValueType::ObjectSet || inputs.as_slice() != [objects, controller] {
        return None;
    }
    *operations = rest;
    Some((true, *out))
}

fn battlefield_count(
    operations: &mut &[Operation],
    player: Register,
    source: Option<Register>,
    uses_target_controller: bool,
) -> Option<(CountedZone, Register)> {
    let (selection, mut selected) = draw_count_selection(operations, player, source)?;
    if (uses_target_controller && !selection.controlled())
        || selection.expansion.is_some()
        || selection.color_negated
        || !matches!(selection.subtypes.as_slice(), [] | [(_, true)])
    {
        return None;
    }
    let comparison = if let Some((comparison, output, rest)) = numeric_filter(operations, selected)
    {
        selected = output;
        *operations = rest;
        Some(comparison)
    } else {
        None
    };
    Some((
        CountedZone::Battlefield {
            selection,
            comparison,
            uses_target_controller,
        },
        selected,
    ))
}

fn numeric_filter(
    mut operations: &[Operation],
    selected: Register,
) -> Option<(Comparison, Register, &[Operation])> {
    let (selector, property, mut inputs) = match operations {
        [Operation::ConstBool { out, value: false }, rest @ ..]
            if out.value_type == ValueType::Bool =>
        {
            operations = rest;
            (
                SelectorKind::ObjectsInSetByManaValue,
                "mana value",
                vec![selected, *out],
            )
        }
        _ => (SelectorKind::ObjectsInSetByPower, "power", vec![selected]),
    };
    let [
        Operation::ConstInt {
            out: comparator,
            value: tag,
        },
        Operation::ConstInt {
            out: threshold,
            value: bound,
        },
        Operation::Select {
            out,
            selector: actual,
            inputs: actual_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        rest @ ..,
    ] = operations
    else {
        return None;
    };
    inputs.extend([*comparator, *threshold]);
    if *actual != selector
        || *actual_inputs != inputs
        || out.value_type != ValueType::ObjectSet
        || comparator.value_type != ValueType::Int
        || threshold.value_type != ValueType::Int
    {
        return None;
    }
    let operator = IntegerComparison::from_tag(u8::try_from(*tag).ok()?)?;
    Some((
        Comparison {
            property,
            operator,
            bound: *bound,
        },
        *out,
        rest,
    ))
}

impl AmountTerm {
    fn any_set(&self, matches: fn(&CountedSet) -> bool) -> bool {
        match self {
            Self::Constant(_) => false,
            Self::Count(set) => matches(set),
            Self::Sum(left, right) => left.any_set(matches) || right.any_set(matches),
            Self::Scaled(value, _) | Self::Divided(value, ..) | Self::Negated(value) => {
                value.any_set(matches)
            }
        }
    }

    fn per_object(&self) -> Option<(&CountedSet, u32)> {
        match self {
            Self::Count(set) => Some((set, 1)),
            Self::Scaled(value, factor) if let Self::Count(set) = value.as_ref() => {
                Some((set, *factor))
            }
            _ => None,
        }
    }

    fn append_total(&self, output: &mut TokenBuilder, catalog: &crate::DefinitionCatalog) {
        match self {
            Self::Constant(value) => output.text(value.to_string()),
            Self::Count(set) => {
                output.text("the number of ");
                set.append_members(output, catalog, true);
            }
            Self::Sum(left, right) => {
                left.append_total(output, catalog);
                output.text(" plus ");
                right.append_total(output, catalog);
            }
            Self::Scaled(value, factor) => {
                output.text(format!("{factor} times ("));
                value.append_total(output, catalog);
                output.text(")");
            }
            Self::Divided(value, divisor, rounding) => {
                if *divisor == 2 && matches!(value.as_ref(), Self::Count(_)) {
                    output.text("half ");
                    value.append_total(output, catalog);
                } else {
                    output.text("(");
                    value.append_total(output, catalog);
                    output.text(format!(") divided by {divisor}"));
                }
                output.text(match rounding {
                    IntegerDivisionRounding::Floor => ", rounded down",
                    IntegerDivisionRounding::Ceiling => ", rounded up",
                    IntegerDivisionRounding::TowardZero => ", rounded toward zero",
                });
            }
            Self::Negated(value) => {
                output.text("the negative of (");
                value.append_total(output, catalog);
                output.text(")");
            }
        }
    }
}

impl CountedAmount {
    pub(super) fn append_total(&self, output: &mut TokenBuilder, catalog: &DefinitionCatalog) {
        self.0.append_total(output, catalog);
    }

    pub(super) fn append_damage(
        &self,
        output: &mut TokenBuilder,
        catalog: &crate::DefinitionCatalog,
        target: &crate::TargetGroupDefinition,
    ) -> Result<(), super::RulesTextErrorKind> {
        let per_object = self.0.per_object().filter(|(_, factor)| *factor > 1);
        if let Some((_, factor)) = per_object {
            output.text(format!(" deals {factor} damage to "));
        } else {
            output.text(" deals damage to ");
        }
        if target.predicate != crate::TargetPredicate::Any {
            output.text("target ");
        }
        output.extend(super::fragments::target_phrase(catalog, target)?);
        if let Some((set, _)) = per_object {
            output.text(" for each ");
            set.append_members(output, catalog, false);
        } else {
            output.text(" equal to ");
            self.0.append_total(output, catalog);
        }
        output.text(".");
        Ok(())
    }

    pub(super) fn append_draw(
        &self,
        output: &mut TokenBuilder,
        catalog: &crate::DefinitionCatalog,
        after_trigger: bool,
    ) {
        output.text(if after_trigger { "draw " } else { "Draw " });
        self.append_card_amount(output, catalog);
    }

    fn append_card_amount(&self, output: &mut TokenBuilder, catalog: &DefinitionCatalog) {
        if let Some((set, factor)) = self.0.per_object() {
            if factor == 1 {
                output.text("a card for each ");
            } else {
                output.text(format!("{factor} cards for each "));
            }
            set.append_members(output, catalog, false);
        } else {
            output.text("cards equal to ");
            self.0.append_total(output, catalog);
        }
    }

    pub(super) fn append_life(
        &self,
        output: &mut TokenBuilder,
        catalog: &crate::DefinitionCatalog,
    ) {
        self.append_life_amount(output, catalog);
        output.text(".");
    }

    fn append_life_amount(&self, output: &mut TokenBuilder, catalog: &crate::DefinitionCatalog) {
        if let Some((set, factor)) = self.0.per_object() {
            output.text(format!("{factor} life for each "));
            set.append_members(output, catalog, false);
        } else {
            output.text("life equal to ");
            self.0.append_total(output, catalog);
        }
    }
}

impl CountedSet {
    fn uses_player_target(&self) -> bool {
        matches!(
            self.zone,
            CountedZone::Battlefield {
                uses_target_controller: true,
                ..
            } | CountedZone::LibrarySize { target: true }
        )
    }

    fn excludes_source(&self) -> bool {
        matches!(&self.zone, CountedZone::Battlefield { selection, .. } if selection.excluded_source.is_some())
    }

    fn append_members(
        &self,
        output: &mut TokenBuilder,
        catalog: &crate::DefinitionCatalog,
        plural: bool,
    ) {
        match &self.zone {
            CountedZone::Battlefield {
                selection,
                comparison,
                uses_target_controller,
            } => append_battlefield(
                output,
                catalog,
                selection,
                comparison.as_ref(),
                self.names.as_ref(),
                plural,
                *uses_target_controller,
            ),
            CountedZone::GraveyardCards(types) => {
                self.append_region_cards(output, catalog, types, plural, " in your graveyard");
            }
            CountedZone::AllGraveyardCards {
                types,
                owned_by_controller,
            } => self.append_region_cards(
                output,
                catalog,
                types,
                plural,
                if *owned_by_controller {
                    " you own in all graveyards"
                } else {
                    " in all graveyards"
                },
            ),
            CountedZone::ExiledCards {
                types,
                owned_by_controller,
            } => self.append_region_cards(
                output,
                catalog,
                types,
                plural,
                if *owned_by_controller {
                    " you own in exile"
                } else {
                    " in exile"
                },
            ),
            CountedZone::HandSize => {
                self.append_region_cards(output, catalog, &[], plural, " in your hand");
            }
            CountedZone::LibrarySize { target } => {
                let region = if *target {
                    " in the target player's library"
                } else {
                    " in your library"
                };
                self.append_region_cards(output, catalog, &[], plural, region);
            }
            CountedZone::Moved {
                selection,
                verb,
                earlier_instruction,
            } => {
                let mut nouns = selection.clone();
                nouns.controller = None;
                append_battlefield(output, catalog, &nouns, None, None, plural, false);
                if selection.controlled() {
                    output.text(if plural {
                        " you controlled that were"
                    } else {
                        " you controlled that was"
                    });
                } else if selection.opponents() {
                    output.text(if plural {
                        " your opponents controlled that were"
                    } else {
                        " an opponent controlled that was"
                    });
                }
                if let Some(instruction) = earlier_instruction {
                    output.text(format!(" {verb} by movement instruction {instruction}"));
                } else {
                    output.text(format!(" {verb} this way"));
                }
            }
        }
    }

    fn append_region_cards(
        &self,
        output: &mut TokenBuilder,
        catalog: &DefinitionCatalog,
        types: &[RegionCardType],
        plural: bool,
        location: &str,
    ) {
        for (index, kind) in types.iter().enumerate() {
            if index > 0 {
                output.text(if index + 1 == types.len() {
                    " or "
                } else {
                    ", "
                });
            }
            output.text(kind.oracle_name().to_ascii_lowercase());
        }
        if !types.is_empty() {
            output.text(" ");
        }
        output.text(if plural { "cards" } else { "card" });
        super::fragments::append_card_names(output, catalog, self.names.as_ref());
        output.text(location);
    }
}

fn append_battlefield(
    output: &mut TokenBuilder,
    catalog: &crate::DefinitionCatalog,
    selection: &Selection,
    comparison: Option<&Comparison>,
    names: Option<&NameFilter>,
    plural: bool,
    uses_target_controller: bool,
) {
    if selection.excluded_source.is_some() {
        output.text("other ");
    }
    if let Some(tapped) = selection.tapped {
        output.text(if tapped { "tapped " } else { "untapped " });
    }
    if selection.nontoken {
        output.text("nontoken ");
    }
    if let Some(color) = selection.color {
        output.token(RulesTextToken::Color(color, TermCase::Lowercase));
        output.text(" ");
    }
    if let [(subtype, true)] = selection.subtypes.as_slice() {
        if plural && selection.types.is_empty() {
            output.text(super::subtype_plural::plural(subtype));
        } else if let Some(id) = catalog.registries.subtypes.id_for(subtype) {
            output.token(RulesTextToken::Subtype(id, TermCase::Canonical));
        } else {
            output.text(subtype);
        }
        if !selection.types.is_empty() {
            output.text(" ");
        }
    }
    if selection.types.is_empty() {
        if selection.subtypes.is_empty() {
            output.text(if plural { "permanents" } else { "permanent" });
        }
    } else {
        let last = selection.types.len() - 1;
        for (index, kind) in selection.types.iter().enumerate() {
            if index > 0 {
                output.text(if index == last { " or " } else { ", " });
            }
            output.text(kind.oracle_name().to_ascii_lowercase());
            if plural {
                output.text("s");
            }
        }
    }
    super::fragments::append_card_names(output, catalog, names);
    if uses_target_controller {
        output.text(" target player controls");
    } else if selection.controlled() {
        output.text(" you control");
    } else if selection.opponents() {
        output.text(" your opponents control");
    }
    if let Some(Comparison {
        property,
        operator,
        bound,
    }) = comparison
    {
        let predicate = match operator {
            IntegerComparison::Equal => bound.to_string(),
            IntegerComparison::NotEqual => format!("other than {bound}"),
            IntegerComparison::LessThan => format!("less than {bound}"),
            IntegerComparison::LessThanOrEqual => format!("{bound} or less"),
            IntegerComparison::GreaterThan => format!("greater than {bound}"),
            IntegerComparison::GreaterThanOrEqual => format!("{bound} or greater"),
        };
        output.text(format!(" with {property} {predicate}"));
    }
}
