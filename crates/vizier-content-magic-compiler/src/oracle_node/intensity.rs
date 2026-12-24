//! Owner of intensity, a number that a digital card keeps in every zone. No
//! rule of the Comprehensive Rules covers it. The starting intensity is printed, so a program adds what
//! intensify added to the card to that constant.
//!
//! Work: one query for each read and one action for each intensify.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::SubType;
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, PerpetualCharacteristic, QueryKind,
    Register, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::object_refs;
use super::objects::is_source;
use super::operation::apply;

/// The starting intensity that the card prints.
pub(super) fn starting(abilities: &[ir::Ability]) -> Option<i64> {
    abilities.iter().find_map(|ability| {
        let mut ability = ability;
        while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
            ability = inner;
        }
        if let ir::Ability::Mechanic {
            mechanic: ir::Mechanic::StartingIntensity,
            amount: Some(ir::Expr::Constant(amount)),
            ..
        } = ability
        {
            Some(*amount)
        } else {
            None
        }
    })
}

/// "Its intensity" of the card of the ability.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    let gap = |gap| NodeCapability::Engine(gap);
    if !is_source(scope, object) {
        return Err(lowering.refuse("Expr", expr, gap("intensity of another card")));
    }
    if scope.static_value {
        return Err(lowering.refuse("Expr", expr, gap("intensity in a static value")));
    }
    let Some(base) = lowering.starting_intensity else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            gap("intensity of a card without a starting intensity"),
        ));
    };
    let card = object_refs::known(lowering, scope, object)?;
    let base = scope.emitter.constant(base);
    scope.emitter.require(Capability::StateQuery);
    let added = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: added,
        kind: QueryKind::IntensityAdded,
        inputs: vec![card],
    });
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedAdd {
        out,
        left: base,
        right: added,
    });
    Ok(out)
}

/// The filter of "cards you own named" or "all Chorus cards you own".
fn named_cards(lowering: &Lowering, filter: &ir::ObjectFilter) -> Option<PerpetualCharacteristic> {
    let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut found = None;
    for part in parts {
        if matches!(part, ir::ObjectFilter::IsCard) {
            continue;
        }
        let one = if let ir::ObjectFilter::Name(name) = part
            && lowering
                .printed_face
                .as_ref()
                .is_some_and(|face| face.name == *name)
        {
            PerpetualCharacteristic::IntensifyNamesakes
        } else if matches!(part, ir::ObjectFilter::Subtype(SubType::Chorus)) {
            PerpetualCharacteristic::IntensifyChorus
        } else {
            return None;
        };
        if found.replace(one).is_some() {
            return None;
        }
    }
    found
}

/// One action on the card of the ability, which names the cards with it.
fn raise(scope: &mut Scope, card: Register, cards: PerpetualCharacteristic, amount: Register) {
    let set = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: set,
        input: card,
    });
    let code = scope.emitter.constant(cards.tag());
    apply(
        scope,
        ActionKind::PerpetualCharacteristic,
        vec![set, code, amount],
        MAXIMUM_BOUNDED_ITEMS,
    );
}

/// "Cards you own named ... intensify by 1."
pub(super) fn all_cards(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    filter: &ir::ObjectFilter,
    owner: &ir::PlayerRef,
) -> Lowered<()> {
    let cards =
        named_cards(lowering, filter).filter(|_| matches!(owner, ir::PlayerRef::AbilityController));
    let Some(cards) = cards else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("intensify of other cards than namesakes or Chorus cards"),
        ));
    };
    let card = object_refs::known(lowering, scope, &ir::ObjectRef::Source)?;
    let amount = scope.emitter.constant(1);
    raise(scope, card, cards, amount);
    Ok(())
}

/// "This creature intensifies", with the amount when it is not one.
pub(super) fn one_card(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    object: &ir::ObjectRef,
    times: Option<&ir::Expr>,
) -> Lowered<()> {
    if !is_source(scope, object) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("intensify of another card"),
        ));
    }
    let card = object_refs::known(lowering, scope, object)?;
    let amount = if let Some(times) = times {
        super::values::lower_int(lowering, scope, times)?
    } else {
        scope.emitter.constant(1)
    };
    raise(scope, card, PerpetualCharacteristic::Intensify, amount);
    Ok(())
}
