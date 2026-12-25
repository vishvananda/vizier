//! "Specialize COST": pay the cost, choose a color and discard a card of that
//! color or of its basic land type, and the creature becomes its version of
//! that color. Activate only as a sorcery.
//!
//! No rule of the Comprehensive Rules covers this digital keyword. The choice
//! of the color is the choice among five abilities, one for each color, so the
//! discard cost of the ability states which card pays for it.

use oracle_ir_grammar::model::{ir, mtg_types::SubType};
use vizier_rules::{ActionKind, Capability, Operation, ProgramKind, ValueType};

use super::activation;
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::frame::{NodeAbility, NodeActivated, NodeBody};
use super::group::{GroupKind, NodeGroup, PartRole, part};
use super::mechanic::Parameters;
use crate::{AbilityZone, ActivationTiming, AdditionalCostExtension, AdditionalCostSpec};

/// Each color with its basic land type, in the order of the versions of a
/// family.
const COLORS: [(ir::ManaColor, SubType); 5] = [
    (ir::ManaColor::White, SubType::Plains),
    (ir::ManaColor::Blue, SubType::Island),
    (ir::ManaColor::Black, SubType::Swamp),
    (ir::ManaColor::Red, SubType::Mountain),
    (ir::ManaColor::Green, SubType::Forest),
];

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    zone: AbilityZone,
) -> Lowered<NodeAbility> {
    let cost = super::mechanic_cast::declared_cost(lowering, ability, parameters)?;
    if cost
        .symbols
        .iter()
        .any(|symbol| matches!(symbol, crate::ManaSymbol::Variable))
    {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("specialize variable cost"),
        ));
    }
    let mut parts = Vec::with_capacity(COLORS.len());
    for (color, (mana_color, land)) in (0..).zip(COLORS) {
        let discarded = ir::ObjectFilter::AnyOf(vec![
            ir::ObjectFilter::Color(mana_color),
            ir::ObjectFilter::Subtype(land),
        ]);
        let object = super::cost::hand_card_predicate(lowering, &discarded)?;
        let mut activation = activation::empty();
        activation.mana_cost = Some(cost.clone());
        activation.timing = ActivationTiming::Sorcery;
        activation.zones = Some(vec![zone]);
        activation.additional_costs = vec![AdditionalCostSpec::Extension(
            AdditionalCostExtension::DiscardMatching { count: 1, object },
        )];
        let activated = NodeAbility::Activated(NodeActivated {
            activation,
            body: NodeBody::from_program(program(color)),
            mana_ability: false,
            keyword: None,
            equip: false,
        });
        parts.push(part(activated, PartRole::Printed));
    }
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Specialize",
        // The face's keyword list names the keyword once, for the ability of
        // the battlefield.
        listed: zone == AbilityZone::Battlefield,
        declaration: None,
        parts,
        catalog: None,
    })))
}

/// The source specializes into the color with this index, while it is still
/// the object that activated the ability (rule 400.7).
fn program(color: i64) -> vizier_rules::Program {
    let mut emitter = Emitter::default();
    let source = emitter.target(ValueType::Target);
    emitter.require(Capability::TargetValidation);
    emitter.push(Operation::ValidateTarget {
        target: source,
        target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
    });
    let color = emitter.constant(color);
    emitter.require(Capability::CoreAction(ActionKind::Specialize));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::Specialize,
        inputs: vec![source, color],
        continuation_slot: None,
        item_bound: 1,
    });
    emitter.finish(ProgramKind::Resolution)
}
