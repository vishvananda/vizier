//! "Gains protection from artifacts or from the color of your choice", and
//! the same with colorless (rules 608.2d and 702.16a).
//!
//! The controller chooses one quality as the effect resolves: option 0 is
//! the fixed quality and options 1 to 5 are the colors in catalog order. One
//! block for each option creates the grant of that quality.
//!
//! Work: six blocks, each one creation.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{DecisionKind, IntegerComparison, Operation, Register, SelectorKind, ValueType};

use super::NodeCapability;
use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering};
use super::continuous::Effect;

/// The quality that no color names.
#[derive(Clone, Copy, Debug)]
pub(super) enum Fixed {
    Artifacts,
    Colorless,
}

/// The answer that waits for the grant that reads it.
#[derive(Clone, Copy, Debug)]
pub(super) struct ProtectionChoice {
    number: Register,
    fixed: Fixed,
}

const COLORS: [ir::ManaColor; 5] = [
    ir::ManaColor::White,
    ir::ManaColor::Blue,
    ir::ManaColor::Black,
    ir::ManaColor::Red,
    ir::ManaColor::Green,
];

/// Whether the choice can stand here. A later instruction reads the answer.
pub(super) fn open(scope: &Scope) -> bool {
    scope.choice.is_none()
        && scope.unread_choice.is_none()
        && scope.protection_choice.is_none()
        && scope.extent != Extent::Whole
        && !scope.final_step
        && matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        )
}

pub(super) fn ask(scope: &mut Scope, fixed: Fixed) {
    let size = scope.emitter.constant(6);
    let number = super::listed_choice::ask_from(
        scope,
        SelectorKind::BranchOptions,
        vec![size],
        DecisionKind::Branch,
        ValueType::Int,
        6,
    );
    scope.protection_choice = Some(ProtectionChoice { number, fixed });
}

/// The keyword action that names "artifacts or a color".
pub(super) fn choose_action(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    if !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController)) || !open(scope) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("choice of a protection quality in this position"),
        ));
    }
    ask(scope, Fixed::Artifacts);
    Ok(())
}

/// Whether this effect is the grant that reads the choice.
pub(super) fn reads(effect: &Effect<'_>) -> bool {
    matches!(
        effect.changes,
        [ir::Change::GrantKeyword(ir::Keyword::Protection(quality))]
            if super::keyword::source_chosen_color(quality)
    )
}

fn grant(filter: ir::ObjectFilter) -> [ir::Change; 1] {
    [ir::Change::GrantKeyword(ir::Keyword::Protection(Box::new(
        ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter,
        },
    )))]
}

/// Create the grant of the chosen quality.
pub(super) fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    choice: ProtectionChoice,
) -> Lowered<()> {
    super::listed_choice::read(scope, choice.number);
    let fixed = match choice.fixed {
        Fixed::Artifacts => ir::ObjectFilter::CardType(CardType::Artifact),
        Fixed::Colorless => ir::ObjectFilter::Color(ir::ManaColor::Colorless),
    };
    let source = scope.continuous_source;
    let affected = scope.affected_sets.clone();
    let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
    let options = std::iter::once(fixed).chain(COLORS.map(ir::ObjectFilter::Color));
    let mut lowered = Ok(());
    for (number, filter) in options.enumerate() {
        let value = scope
            .emitter
            .constant(i64::try_from(number).unwrap_or(i64::MAX));
        let taken = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out: taken,
            left: choice.number,
            right: value,
            comparison: IntegerComparison::Equal,
        });
        scope.affected_sets.clone_from(&affected);
        scope.emitter.open_block();
        let changes = grant(filter);
        lowered =
            super::continuous::create(lowering, scope, operation, &effect.with_changes(&changes));
        let operations = scope.emitter.close_block();
        if lowered.is_err() {
            break;
        }
        if let Some(slot) = super::flow::unsupported_in_branch(&operations) {
            lowered = Err(lowering.refuse("Operation", operation, NodeCapability::Engine(slot)));
            break;
        }
        scope.emitter.push(super::flow::conditional(
            taken,
            false,
            operations,
            Vec::new(),
        ));
    }
    scope.extent = extent;
    scope.continuous_source = source;
    scope.affected_sets = affected;
    lowered
}
