//! The parts of "look at an opponent's hand, then choose" as a permanent
//! enters (rules 614.12a and 701.20e).

use oracle_ir_grammar::model::ir;
use vizier_rules::ListedTypes;

use crate::EntryValueKind;

/// Whether the controller looks at the whole hand of one opponent of their
/// choice.
pub(super) fn is_one(instruction: &ir::Instruction) -> bool {
    let ir::Instruction::Effect {
        operation:
            ir::Operation::LookAt {
                objects:
                    ir::ObjectSet::Zone {
                        filter,
                        kind: ir::ObjectKind::Card,
                        scope:
                            ir::ZoneScope::Players {
                                players: ir::PlayerSet::One(ir::PlayerRef::OneOf(set)),
                                zone: ir::EventZone::Hand,
                            },
                    },
                player: ir::PlayerRef::AbilityController,
            },
        ..
    } = instruction
    else {
        return false;
    };
    matches!(filter, ir::ObjectFilter::Any)
        && matches!(set.as_ref(), ir::PlayerSet::OpponentsOf(player)
            if matches!(player, ir::PlayerRef::AbilityController))
}

/// "Choose a card type other than creature."
pub(super) fn noncreature_card_type(
    choosers: &ir::PlayerSet,
    kind: ir::ValueKind,
    terms: &ir::ChoiceTerms,
) -> Option<EntryValueKind> {
    let [ir::Operand::Vocabulary { family, form }] = terms.except.as_slice() else {
        return None;
    };
    let mut rest = terms.clone();
    rest.except.clear();
    (kind == ir::ValueKind::CardType
        && family == "CardType"
        && form == "Creature"
        && terms.options.is_empty()
        && !terms.ordered
        && matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(1)))
        && crate::oracle_node::chosen::public_controller(choosers, &rest))
    .then_some(EntryValueKind::Listed(ListedTypes::NoncreatureCardTypes))
}
