//! "Empower Jace N." The pinned Comprehensive Rules do not state this action,
//! so it is taken from the reminder text of the printed cards: "Put N loyalty
//! counters on a Jace token you control. If you don't control one, first
//! create a blue Jace planeswalker token with "[−1]: Surveil 1" and "[−3]:
//! Draw a card.""
//!
//! The action is two ordinary instructions, lowered by their owners. The
//! first creates one Jace token less the Jace tokens that the player
//! controls, so one token at most. The second puts the counters on one Jace
//! token that the player chooses. The player keeps priority until both are
//! done, so no state-based action sees the token without loyalty (rule
//! 704.3). The selection after the creation makes the engine commit each
//! instruction before the next, so both counts read the current state.
//!
//! Work: one count and one selection over the battlefield.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir::counter::{CounterKind, CounterName};
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CardType, SubType};
use vizier_content_magic::RulesTextToken;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, PrintedFace};
use super::{keyword_action, operation, tokens, values};
use crate::{SourceDisplay, SourceToken};

/// The quotations of the reminder text, which give the token's abilities
/// their printed text.
const TOKEN_TEXT: &str =
    "a blue Jace planeswalker token with \"−1: Surveil 1.\" and \"−3: Draw a card.\"";

pub(super) fn empower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::Operation,
    actor: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    keyword_action::controller_acts(lowering, node, actor)?;
    let player = keyword_action::single_actor(lowering, scope, actor)?;
    let missing = ir::Expr::Subtract(
        Box::new(ir::Expr::Constant(1)),
        Box::new(ir::Expr::CountObjects(Box::new(jace_tokens()))),
    );
    let missing = values::nonnegative(lowering, scope, &missing)?;
    let display = SourceDisplay {
        tokens: vec![SourceToken::Fixed(RulesTextToken::Text(
            TOKEN_TEXT.to_owned(),
        ))],
    };
    let face = PrintedFace {
        name: String::new(),
        modal_spell: false,
        optional_cost: None,
        card_types: vec![CardType::Planeswalker],
        reveals_top: false,
        devours_other_than_creatures: false,
        sacrifices_forests: false,
    };
    let token = lowering.on_token(None, face, Some(&display), |token| {
        tokens::recipe(
            token,
            &ir::TokenWords::CreatingEffect,
            &ir::TokenRecipe::Defined(jace()),
        )
    })?;
    tokens::propose_defined(scope, token, player, missing);
    operation::lower_operation(lowering, scope, &loyalty(amount))
}

/// "A Jace token you control."
fn jace_tokens() -> ir::ObjectSet {
    ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::Token,
            ir::ObjectFilter::Subtype(SubType::Jace),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ]),
    }
}

/// "Put N loyalty counters on a Jace token you control."
fn loyalty(amount: &ir::Expr) -> ir::Operation {
    ir::Operation::PutCounters {
        placements: vec![ir::CounterPlacement {
            recipients: ir::Recipients::Objects(jace_tokens()),
            kind: CounterKind::Named(CounterName::LoyaltyCounter),
            amount: amount.clone(),
            selection: Some(ir::SelectionChoice {
                player: ir::PlayerRef::AbilityController,
                count: ir::Count::Exactly(ir::Expr::Constant(1)),
            }),
        }],
    }
}

fn jace() -> ir::TokenDefinition {
    let controller = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    ir::TokenDefinition {
        name: ir::TokenName::FromSubtypes,
        colors: vec![ir::ManaColor::Blue],
        chosen_color: false,
        chosen_creature_type: false,
        supertypes: Vec::new(),
        card_types: vec![CardType::Planeswalker],
        subtypes: vec![SubType::Jace],
        power_toughness: None,
        abilities: vec![
            loyalty_ability(
                -1,
                ir::Operation::Surveil {
                    players: controller.clone(),
                    amount: ir::Expr::Constant(1),
                },
            ),
            loyalty_ability(
                -3,
                ir::Operation::Draw {
                    players: controller,
                    amount: ir::Expr::Constant(1),
                },
            ),
        ],
        abilities_of: None,
    }
}

fn loyalty_ability(change: i64, operation: ir::Operation) -> ir::Ability {
    ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost: ir::Cost {
            parts: vec![ir::CostPart::Loyalty(ir::Expr::Constant(change))],
        },
        // A loyalty ability is used only as a sorcery (rule 606.3).
        limits: ir::ActivationLimits {
            once: false,
            once_each_turn: false,
            sorcery: true,
            condition: None,
            activators: None,
            keyword: None,
            modifiers: Vec::new(),
        },
        announcement: ir::Announcement {
            targets: Vec::new(),
            modes: None,
        },
        body: ir::Program {
            instructions: vec![ir::Instruction::Effect {
                result: ir::ResultId(0),
                operation,
            }],
        },
    }
}
