//! A filter that reads a chosen value. A resolution can make the choice
//! itself (CR 608.2d): the engine asks before the first effect, and the
//! predicate reads the register. Otherwise the value is the one that the
//! source chose as it entered (CR 607.2d): the predicate reads it from the
//! source each time, and matches nothing while there is no choice.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, DecisionKind, MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind, Register, SelectorKind,
    ValueType,
};

use super::bindings::Scope;
use super::chosen::Choice;
use super::context::{Lowered, Lowering, NodeCapability};
use super::filter::Input;
use super::replacement::EntryChoice;
use crate::EntryValueKind;

/// What the filter tests its objects against.
pub(super) enum Read {
    /// The creature type that this resolution chose.
    Subtype(Register),
    /// The color that this resolution chose.
    Color(Register),
    /// The card name that this resolution chose.
    CardName(Register),
    /// The deck card type that this resolution chose.
    CardType(Register),
    /// The entry choice of the source, of this kind.
    Entry(EntryValueKind),
}

/// The value that a `Chosen(kind)` filter names. `source_named` says whether
/// the reader of the predicate can supply the source object.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    source_named: bool,
    filter: &ir::ObjectFilter,
    kind: ir::ValueKind,
) -> Lowered<Read> {
    use ir::ValueKind as K;
    // A choice of this resolution is the one that its later text names.
    if kind == K::CreatureType {
        if let Some(register) = scope.chosen_subtypes {
            super::listed_choice::read(scope, register);
            return Ok(Read::Subtype(register));
        }
        if let Some(register) = scope.chosen_subtype {
            super::listed_choice::read(scope, register);
            return Ok(Read::Subtype(register));
        }
        if matches!(scope.choice, Some(Choice::CreatureType { .. })) {
            return Ok(Read::Subtype(subtype(scope)));
        }
    }
    if kind == K::Color {
        if let Some(register) = scope.chosen_color {
            super::listed_choice::read(scope, register);
            return Ok(Read::Color(register));
        }
        if matches!(scope.choice, Some(Choice::Color)) {
            let chosen = ask(
                scope,
                SelectorKind::ColorOptions,
                None,
                DecisionKind::Color,
                ValueType::Color,
                5,
            );
            scope.chosen_color = Some(chosen);
            return Ok(Read::Color(chosen));
        }
    }
    if matches!(kind, K::CardName | K::Name)
        && let Some(chosen) = card_name(scope)
    {
        return Ok(Read::CardName(chosen));
    }
    if matches!(kind, K::CardType | K::PermanentType)
        && let Some(register) = scope.chosen_card_type
    {
        super::listed_choice::read(scope, register);
        return Ok(Read::CardType(register));
    }
    let entry = match kind {
        K::Color => Some(EntryValueKind::Color),
        K::CreatureType => Some(EntryValueKind::CreatureType),
        K::LandType | K::BasicLandType => Some(EntryValueKind::BasicLandType),
        K::CardType => Some(EntryValueKind::CardType),
        // The restriction of the source's own name choice is its kind.
        K::CardName | K::Name => lowering.entry_value.and_then(|choice| match choice {
            EntryChoice::Single(kind @ EntryValueKind::CardName(_)) => Some(kind),
            EntryChoice::Single(_)
            | EntryChoice::LandPair
            | EntryChoice::ColorPair
            | EntryChoice::ColorAndOpponent
            | EntryChoice::CreatureTypeAndColor => None,
        }),
        K::ColorOrColorless
        | K::Number
        | K::Parity
        | K::Direction
        | K::Word
        | K::Player
        | K::Ability
        | K::ColorWord
        | K::PlaneswalkerType
        | K::Recipient
        | K::Filter
        | K::Object
        | K::PermanentType
        | K::NonbasicLandType
        | K::Letter
        | K::Action
        | K::ColorAndCreatureType
        | K::MagicArtist => None,
    };
    let Some(entry) = entry.filter(|entry| declared(lowering, *entry)) else {
        return Err(lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(unheld(kind))));
    };
    if !source_named {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("entry choice read by a rule that cannot name its source"),
        ));
    }
    Ok(Read::Entry(entry))
}

/// The card name that this resolution chose, asked at its first reader.
pub(super) fn card_name(scope: &mut Scope) -> Option<Register> {
    if let Some(register) = scope.chosen_name {
        return Some(register);
    }
    let Some(Choice::CardName(restriction)) = scope.choice else {
        return None;
    };
    let limit =
        (restriction != crate::NameRestriction::Any).then(|| i64::from(restriction.index()));
    let chosen = ask(
        scope,
        SelectorKind::CardNameOptions,
        limit,
        DecisionKind::NameCard,
        ValueType::CardName,
        MAXIMUM_BOUNDED_ITEMS,
    );
    scope.chosen_name = Some(chosen);
    Some(chosen)
}

/// What the engine lacks for a chosen value that the filter cannot read.
fn unheld(kind: ir::ValueKind) -> &'static str {
    use ir::ValueKind as K;
    match kind {
        K::Color | K::CreatureType | K::LandType | K::BasicLandType => {
            "choice that no single entry choice of the face makes"
        }
        K::CardType => "card type chosen by a resolution",
        K::CardName | K::Name => "card name chosen for a filter",
        K::Number | K::Parity => "number or parity chosen for a filter",
        K::Player | K::Recipient => "player chosen for a filter",
        K::ColorOrColorless
        | K::Direction
        | K::Word
        | K::Ability
        | K::ColorWord
        | K::PlaneswalkerType
        | K::Filter
        | K::Object
        | K::PermanentType
        | K::NonbasicLandType
        | K::Letter
        | K::Action
        | K::ColorAndCreatureType
        | K::MagicArtist => "chosen value of this kind",
    }
}

/// Whether this face makes exactly one entry choice of this kind.
pub(super) fn declared(lowering: &Lowering, kind: EntryValueKind) -> bool {
    lowering.entry_value.is_some_and(|choice| match choice {
        EntryChoice::Single(declared) => {
            declared.quality() == kind
                || kind == EntryValueKind::Color && declared.excluded_color_index().is_some()
        }
        EntryChoice::ColorAndOpponent => kind == EntryValueKind::Color,
        EntryChoice::CreatureTypeAndColor => {
            matches!(kind, EntryValueKind::Color | EntryValueKind::CreatureType)
        }
        // A pair has no unique single value of its domain.
        EntryChoice::LandPair | EntryChoice::ColorPair => false,
    })
}

/// Whether the program of a static rule can supply these filter inputs:
/// subtype words, then at most the source, whose entry choice an atom reads.
/// The engine reads the inputs of the rule in this order.
pub(super) fn static_inputs(inputs: &[Input]) -> bool {
    let words = if let Some((Input::Source, words)) = inputs.split_last() {
        words
    } else {
        inputs
    };
    words.iter().all(|input| {
        matches!(input, Input::Subtype(name) if !vizier_content_magic::is_land_subtype(name))
    })
}

/// The register of the color that this resolution chooses, asked for once.
pub(super) fn color(scope: &mut Scope) -> Register {
    if let Some(register) = scope.chosen_color {
        super::listed_choice::read(scope, register);
        return register;
    }
    let chosen = ask(
        scope,
        SelectorKind::ColorOptions,
        None,
        DecisionKind::Color,
        ValueType::Color,
        5,
    );
    scope.chosen_color = Some(chosen);
    chosen
}

/// The register of the creature type that this resolution chooses, asked for
/// once.
pub(super) fn subtype(scope: &mut Scope) -> Register {
    if let Some(register) = scope.chosen_subtype {
        super::listed_choice::read(scope, register);
        return register;
    }
    let except_wall = matches!(
        scope.choice,
        Some(Choice::CreatureType { except_wall: true })
    );
    let chosen = ask(
        scope,
        SelectorKind::CreatureTypeOptions,
        except_wall.then_some(1),
        DecisionKind::CreatureType,
        ValueType::Subtype,
        MAXIMUM_BOUNDED_ITEMS,
    );
    scope.chosen_subtype = Some(chosen);
    chosen
}

/// Ask for a value ahead of every operation of the body. `chosen::bind` admits
/// a choice only before the first operation, so this is its place in the text,
/// nothing has changed yet and the position of the decision can be rebuilt.
fn ask(
    scope: &mut Scope,
    selector: SelectorKind,
    // The number that narrows the offered values, if the choice prints one.
    limit: Option<i64>,
    kind: DecisionKind,
    value_type: ValueType,
    maximum: u16,
) -> Register {
    let player = if let Some(Choice::ColorByController(target)) = scope.choice {
        let player = scope.emitter.register(ValueType::Player);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push_prelude(Operation::Query {
            out: player,
            kind: QueryKind::TargetController,
            inputs: vec![target],
        });
        player
    } else {
        scope.controller()
    };
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let chosen = scope.emitter.register(value_type);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    let inputs = limit.map_or_else(Vec::new, |value| {
        let out = scope.emitter.register(ValueType::Int);
        scope
            .emitter
            .push_prelude(Operation::ConstInt { out, value });
        vec![out]
    });
    scope.emitter.push_prelude(Operation::Select {
        out: options,
        selector,
        inputs,
        maximum,
    });
    scope.emitter.push_prelude(Operation::Choose {
        out: chosen,
        player,
        options,
        kind,
        continuation_slot,
        maximum: 1,
    });
    scope.choice = None;
    chosen
}
