//! A value that a resolving instruction asks one named player for where the
//! instruction stands in the text (rule 608.2d). The answer is a register
//! that each later instruction reads, in a filter or in a change.
//!
//! A keyword from a printed list is a number among the options. Each effect
//! that gives "that ability" runs under the test of each number, so the
//! staged sequence rule rebuilds the wait as for any answer of one value.
//! An untargeted activated ability that gives it to its source keeps one mode
//! for each keyword (`chosen`), which the rules text reads.
//!
//! A color or a creature type that is the first instruction of a spell or an
//! activated ability stays with `chosen`, which asks before every operation.
//!
//! Work: one pass over the printed options, at most `BRANCH_OPTIONS`, and one
//! block for each keyword of a list.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    BRANCH_OPTIONS, Capability, ContributionKind, DecisionKind, IntegerComparison,
    MAXIMUM_BOUNDED_ITEMS, Operation, Register, SelectorKind, ValueType,
};

use super::bindings::{Extent, Resolution, Scope};
use super::chosen::Choice;
use super::context::{Lowered, Lowering, NodeCapability};
use super::continuous::Effect;

/// The keywords of a printed list, and the number that the player named.
#[derive(Debug, Clone)]
pub(super) struct ListedKeywords {
    number: Register,
    keywords: Vec<crate::GrantedKeyword>,
}

/// The engine makes a resolution object choice, such as the Army of an amass,
/// outside the program. It admits no program that also asks in its own place.
pub(super) fn admit(lowering: &mut Lowering, body: &ir::Program, scope: &Scope) -> Lowered<()> {
    if scope.placed_choices == 0 || scope.object_choice.is_none() {
        return Ok(());
    }
    Err(lowering.refuse(
        "Program",
        body,
        NodeCapability::Engine("choice beside a resolution object choice"),
    ))
}

/// Ask here, if the choice is one that stands in its own place. `None` leaves
/// the operation to the other owners.
pub(super) fn bind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choosers: &ir::PlayerSet,
    kind: ir::ValueKind,
    terms: &ir::ChoiceTerms,
) -> Option<Lowered<()>> {
    use ir::ValueKind as K;
    let ir::PlayerSet::One(chooser) = choosers else {
        return None;
    };
    // A later instruction reads the answer, so this one is not the last.
    if terms.secret
        || terms.unchosen
        || terms.random
        || !terms.except.is_empty()
        || terms.ordered
        || !super::chosen::exactly(terms, 1)
        || scope.choice.is_some()
        // One answer at a time waits for its reader.
        || scope.unread_choice.is_some()
        || scope.extent == Extent::Whole
        || scope.final_step
        || !matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        )
    {
        return None;
    }
    // Only a number is asked of a player other than the controller: each
    // other kind has an owner that the controller alone can use.
    let by_controller = matches!(chooser, ir::PlayerRef::AbilityController);
    if !by_controller && kind != K::Number {
        return None;
    }
    match kind {
        // `chosen` asks an untargeted activated ability when its next effect
        // is known, because the source then has one mode for each keyword.
        K::Ability
            if scope.resolution == Resolution::Activated
                && scope.extent == Extent::Step
                && scope.emitter.body_is_empty()
                && !scope.bindings.announces() =>
        {
            None
        }
        K::Ability => Some(if scope.listed_keywords.is_some() {
            Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("second ability choice of one resolution"),
            ))
        } else {
            printed(lowering, operation, &terms.options).map(|keywords| hold(scope, keywords))
        }),
        K::Color => {
            let any = terms.options.is_empty()
                || matches!(terms.options.as_slice(),
                    [ir::Operand::Term { family, form, operands }]
                        if family == "ChoosableColor" && form == "AnyColor" && operands.is_empty());
            (any && stands_here(lowering, scope, crate::EntryValueKind::Color)
                && scope.chosen_color.is_none())
            .then(|| {
                let answer = ask(
                    scope,
                    SelectorKind::ColorOptions,
                    DecisionKind::Color,
                    ValueType::Color,
                    5,
                );
                scope.chosen_color = Some(answer);
                Ok(())
            })
        }
        K::CreatureType => (terms.options.is_empty()
            && stands_here(lowering, scope, crate::EntryValueKind::CreatureType)
            && scope.chosen_subtype.is_none())
        .then(|| {
            let answer = ask(
                scope,
                SelectorKind::CreatureTypeOptions,
                DecisionKind::CreatureType,
                ValueType::Subtype,
                MAXIMUM_BOUNDED_ITEMS,
            );
            scope.chosen_subtype = Some(answer);
            Ok(())
        }),
        K::BasicLandType => {
            (terms.options.is_empty() && scope.chosen_basic_land.is_none()).then(|| {
                let answer = ask(
                    scope,
                    SelectorKind::BasicLandTypeOptions,
                    DecisionKind::BasicLandType,
                    ValueType::BasicLandType,
                    5,
                );
                scope.chosen_basic_land = Some(answer);
                Ok(())
            })
        }
        K::Parity => (terms.options.is_empty() && scope.chosen_parity.is_none()).then(|| {
            scope.chosen_parity = Some(ask_parity(scope));
            Ok(())
        }),
        K::CardType | K::PermanentType => {
            (scope.chosen_card_type.is_none()).then_some(())?;
            let mask = card_type_mask(kind, &terms.options)?;
            Some({
                let maximum = u16::try_from(mask.count_ones()).expect("9-bit mask");
                let input = scope.emitter.constant(i64::from(mask));
                let answer = ask_from(
                    scope,
                    SelectorKind::CardTypeOptions,
                    vec![input],
                    DecisionKind::CardType,
                    ValueType::Int,
                    maximum,
                );
                scope.chosen_card_type = Some(answer);
                Ok(())
            })
        }
        K::Number => {
            if scope.chosen_number.is_some() {
                return None;
            }
            let (min, max) = offered_numbers(&terms.options)?;
            Some(
                lowering
                    .field("choosers", |lowering| {
                        super::players::lower_player(lowering, scope, chooser)
                    })
                    .map(|player| scope.chosen_number = Some(ask_number(scope, player, min, max))),
            )
        }
        K::ColorOrColorless => super::protection_choice::open(scope).then(|| {
            super::protection_choice::ask(scope, super::protection_choice::Fixed::Colorless);
            Ok(())
        }),
        K::CardName
        | K::Direction
        | K::LandType
        | K::Word
        | K::Player
        | K::ColorWord
        | K::PlaneswalkerType
        | K::Recipient
        | K::Filter
        | K::Object
        | K::NonbasicLandType
        | K::Letter
        | K::Action
        | K::ColorAndCreatureType
        | K::Name
        | K::MagicArtist => None,
    }
}

/// The numbers that are offered: a printed run of integers, or each number
/// from 0 or from the printed bound up to the largest that the engine offers.
/// No count or mana value that a game reads it against is larger.
fn offered_numbers(options: &[ir::Operand]) -> Option<(u8, u8)> {
    let largest = vizier_rules::NUMBER_RANGE_MAX;
    let bound = |value: i64| u8::try_from(value).ok().filter(|value| *value <= largest);
    let Some((first, rest)) = options.split_first() else {
        return Some((0, largest));
    };
    if let ir::Operand::Comparison(comparison, ir::Expr::Constant(value)) = first {
        let least = match comparison {
            ir::Comparison::Greater => value.checked_add(1)?,
            ir::Comparison::GreaterOrEqual => *value,
            ir::Comparison::Equal
            | ir::Comparison::NotEqual
            | ir::Comparison::Less
            | ir::Comparison::LessOrEqual
            | ir::Comparison::SameParity
            | ir::Comparison::DifferentParity => return None,
        };
        return rest.is_empty().then_some((bound(least)?, largest));
    }
    let ir::Operand::Integer(minimum) = first else {
        return None;
    };
    let maximum = rest.iter().try_fold(*minimum, |previous, item| {
        let ir::Operand::Integer(value) = item else {
            return None;
        };
        (previous.checked_add(1)? == *value).then_some(*value)
    })?;
    Some((bound(*minimum)?, bound(maximum)?))
}

/// Ask the player for one number of the run. The answer is unread until an
/// expression takes it.
fn ask_number(scope: &mut Scope, player: Register, minimum: u8, maximum: u8) -> Register {
    let low = scope.emitter.constant(i64::from(minimum));
    let high = scope.emitter.constant(i64::from(maximum));
    ask_of(
        scope,
        player,
        SelectorKind::NumberRangeOptions,
        vec![low, high],
        (DecisionKind::Branch, ValueType::Int),
        u16::from(maximum - minimum) + 1,
    )
}

/// The 9-bit `DeckCardType` mask for a card-type or permanent-type choice.
/// Returns `None` when any printed option is outside the nine deck types.
fn card_type_mask(kind: ir::ValueKind, options: &[ir::Operand]) -> Option<u16> {
    if options.is_empty() {
        return match kind {
            ir::ValueKind::CardType => Some(vizier_content_magic::DeckCardType::ALL_MASK),
            ir::ValueKind::PermanentType => {
                Some(vizier_content_magic::DeckCardType::PERMANENT_MASK)
            }
            ir::ValueKind::Color
            | ir::ValueKind::ColorOrColorless
            | ir::ValueKind::CreatureType
            | ir::ValueKind::BasicLandType
            | ir::ValueKind::CardName
            | ir::ValueKind::Number
            | ir::ValueKind::Parity
            | ir::ValueKind::Direction
            | ir::ValueKind::LandType
            | ir::ValueKind::Word
            | ir::ValueKind::Player
            | ir::ValueKind::Ability
            | ir::ValueKind::ColorWord
            | ir::ValueKind::PlaneswalkerType
            | ir::ValueKind::Recipient
            | ir::ValueKind::Filter
            | ir::ValueKind::Object
            | ir::ValueKind::NonbasicLandType
            | ir::ValueKind::Letter
            | ir::ValueKind::Action
            | ir::ValueKind::ColorAndCreatureType
            | ir::ValueKind::Name
            | ir::ValueKind::MagicArtist => None,
        };
    }
    let mut mask = 0_u16;
    for option in options {
        let ir::Operand::Vocabulary { family, form } = option else {
            return None;
        };
        if family != "CardType" {
            return None;
        }
        let card_type = vizier_content_magic::DeckCardType::from_oracle_name(form)?;
        if kind == ir::ValueKind::PermanentType
            && vizier_content_magic::DeckCardType::PERMANENT_MASK & card_type.bit() == 0
        {
            return None;
        }
        mask |= card_type.bit();
    }
    (mask.count_ones() >= 2).then_some(mask)
}

/// Whether a color or a creature type is asked here and not ahead of the body,
/// and no entry choice of the face could be read in its place.
fn stands_here(lowering: &Lowering, scope: &Scope, kind: crate::EntryValueKind) -> bool {
    (scope.resolution == Resolution::Triggered || !scope.emitter.body_is_empty())
        && !super::chosen_filter::declared(lowering, kind)
}

/// The keywords of a printed list, each once.
pub(super) fn printed(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    options: &[ir::Operand],
) -> Lowered<Vec<crate::GrantedKeyword>> {
    let refuse = |lowering: &mut Lowering, gap| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    if !u8::try_from(options.len()).is_ok_and(|count| BRANCH_OPTIONS.contains(&count)) {
        return Err(refuse(lowering, "ability choice of this many options"));
    }
    let mut keywords = Vec::with_capacity(options.len());
    lowering.each("options", options, |lowering, item| {
        // A list to gain holds abilities, and a list to lose holds the names
        // of keywords.
        let keyword = if let ir::Operand::Ability(ability) = item {
            if let ir::Ability::Keyword(keyword) = ability.as_ref() {
                super::keyword::marker(lowering, keyword)?
            } else if matches!(
                ability.as_ref(),
                ir::Ability::Mechanic {
                    mechanic: ir::Mechanic::Banding,
                    amount: None,
                    cost: None,
                    filter: None,
                }
            ) {
                crate::GrantedKeyword::Banding
            } else {
                return Err(refuse(lowering, "chosen ability that is no keyword"));
            }
        } else if matches!(item, ir::Operand::Term { .. }) {
            super::keyword::removed(lowering, item)?
        } else {
            return Err(refuse(lowering, "ability choice between values"));
        };
        if keywords.contains(&keyword) {
            return Err(refuse(lowering, "ability choice that repeats an option"));
        }
        keywords.push(keyword);
        Ok(())
    })?;
    Ok(keywords)
}

/// Ask "odd or even": option 0 is even and option 1 is odd, which is the
/// remainder of the numbers of that quality.
fn ask_parity(scope: &mut Scope) -> Register {
    let size = scope.emitter.constant(2);
    ask_from(
        scope,
        SelectorKind::BranchOptions,
        vec![size],
        DecisionKind::Branch,
        ValueType::Int,
        2,
    )
}

/// Ask which keyword of the list, as a number among the options.
fn hold(scope: &mut Scope, keywords: Vec<crate::GrantedKeyword>) {
    let count = u16::try_from(keywords.len()).expect("a printed list is bounded");
    let size = scope.emitter.constant(i64::from(count));
    let number = ask_from(
        scope,
        SelectorKind::BranchOptions,
        vec![size],
        DecisionKind::Branch,
        ValueType::Int,
        count,
    );
    scope.listed_keywords = Some(ListedKeywords { number, keywords });
}

/// An effect other than the modes of the source takes the choice that
/// `chosen` holds. It is the next instruction, so this is the place of the
/// choice.
pub(super) fn take_held(scope: &mut Scope, effect: &Effect<'_>) {
    if !scope.emitter.body_is_empty() || super::chosen::source_modes(scope, effect) {
        return;
    }
    if let Some(Choice::Keyword(keywords)) = &scope.choice {
        let keywords = keywords.clone();
        scope.choice = None;
        hold(scope, keywords);
    }
}

fn ask(
    scope: &mut Scope,
    selector: SelectorKind,
    kind: DecisionKind,
    value_type: ValueType,
    maximum: u16,
) -> Register {
    ask_from(scope, selector, Vec::new(), kind, value_type, maximum)
}

/// Ask the controller at the present place of the program. The answer is
/// unread until a filter or a change takes it.
pub(super) fn ask_from(
    scope: &mut Scope,
    selector: SelectorKind,
    inputs: Vec<Register>,
    kind: DecisionKind,
    value_type: ValueType,
    maximum: u16,
) -> Register {
    let player = scope.controller();
    ask_of(scope, player, selector, inputs, (kind, value_type), maximum)
}

/// The same question to the player in the register.
fn ask_of(
    scope: &mut Scope,
    player: Register,
    selector: SelectorKind,
    inputs: Vec<Register>,
    (kind, value_type): (DecisionKind, ValueType),
    maximum: u16,
) -> Register {
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let chosen = scope.emitter.register(value_type);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector,
        inputs,
        maximum,
    });
    scope.emitter.push(Operation::Choose {
        out: chosen,
        player,
        options,
        kind,
        continuation_slot,
        maximum: 1,
    });
    scope.unread_choice = Some(chosen);
    scope.placed_choices += 1;
    chosen
}

/// A filter or a change took this answer.
pub(super) fn read(scope: &mut Scope, register: Register) {
    if scope.unread_choice == Some(register) {
        scope.unread_choice = None;
    }
}

/// The contribution that gives the recipient the type that an earlier
/// instruction of this resolution chose, and the register of that type.
pub(super) fn chosen_type(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    kind: ir::ValueKind,
    mode: &ir::ChangeMode,
) -> Lowered<(ContributionKind, Register)> {
    let (contribution, answer) = match kind {
        ir::ValueKind::CreatureType => (ContributionKind::SetCreatureType, scope.chosen_subtype),
        ir::ValueKind::LandType | ir::ValueKind::BasicLandType => (
            ContributionKind::SetChosenBasicLandType,
            scope.chosen_basic_land,
        ),
        ir::ValueKind::Color
        | ir::ValueKind::ColorOrColorless
        | ir::ValueKind::CardType
        | ir::ValueKind::CardName
        | ir::ValueKind::Number
        | ir::ValueKind::Parity
        | ir::ValueKind::Direction
        | ir::ValueKind::Word
        | ir::ValueKind::Player
        | ir::ValueKind::Ability
        | ir::ValueKind::ColorWord
        | ir::ValueKind::PlaneswalkerType
        | ir::ValueKind::Recipient
        | ir::ValueKind::Filter
        | ir::ValueKind::Object
        | ir::ValueKind::PermanentType
        | ir::ValueKind::NonbasicLandType
        | ir::ValueKind::Letter
        | ir::ValueKind::Action
        | ir::ValueKind::ColorAndCreatureType
        | ir::ValueKind::Name
        | ir::ValueKind::MagicArtist => {
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("continuous effect from a chosen value of this kind"),
            ));
        }
    };
    let gap = match mode {
        ir::ChangeMode::Set => None,
        ir::ChangeMode::Add => Some("chosen type in addition to the other types"),
    };
    if let Some(gap) = gap {
        return Err(lowering.refuse("Change", change, NodeCapability::Engine(gap)));
    }
    let Some(answer) = answer else {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("continuous effect from a type that no resolution chose"),
        ));
    };
    read(scope, answer);
    Ok((contribution, answer))
}

/// Create the effect that gives the chosen ability: one block for each
/// keyword of the list, under the test of its number.
pub(super) fn keyword_effect(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    listed: &ListedKeywords,
) -> Lowered<()> {
    read(scope, listed.number);
    // Each block starts from what was before the choice. A register that one
    // block defines is not defined after it.
    let continuous = scope.continuous.clone();
    let repeatable = scope.continuous_repeatable;
    let source = scope.continuous_source;
    let affected = scope.affected_sets.clone();
    let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
    let held = scope.listed_keywords.take();
    let mut common = None;
    let lowered = lowering.field("changes", |lowering| {
        for (number, keyword) in listed.keywords.iter().enumerate() {
            let value = scope
                .emitter
                .constant(i64::try_from(number).unwrap_or(i64::MAX));
            let taken = scope.emitter.register(ValueType::Bool);
            scope.emitter.push(Operation::CompareInt {
                out: taken,
                left: listed.number,
                right: value,
                comparison: IntegerComparison::Equal,
            });
            scope.continuous.clone_from(&continuous);
            scope.continuous_repeatable = repeatable;
            scope.affected_sets.clone_from(&affected);
            scope.chosen_keyword = Some(*keyword);
            scope.emitter.open_block();
            let created = super::continuous::create(lowering, scope, operation, effect);
            let operations = scope.emitter.close_block();
            created?;
            if let Some(slot) = super::flow::unsupported_in_branch(&operations) {
                return Err(lowering.refuse("Operation", operation, NodeCapability::Engine(slot)));
            }
            // Each block captures its own values under the same tags, so one
            // list of contributions serves all of them.
            if common
                .as_ref()
                .is_some_and(|programs| *programs != scope.continuous)
            {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine("contributions that differ with the chosen ability"),
                ));
            }
            common.get_or_insert_with(|| scope.continuous.clone());
            scope.emitter.push(super::flow::conditional(
                taken,
                false,
                operations,
                Vec::new(),
            ));
        }
        Ok(())
    });
    scope.extent = extent;
    scope.chosen_keyword = None;
    scope.continuous_source = source;
    scope.affected_sets = affected;
    scope.listed_keywords = held;
    lowered
}
