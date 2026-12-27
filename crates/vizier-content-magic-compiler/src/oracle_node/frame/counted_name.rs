//! A card that the spells of one name count as a card of that name.
use oracle_ir_grammar::model::ir;
use vizier_rules::{ObjectPredicate, Operation, ProgramKind, ProhibitedAct, SemanticNamespace};

use super::{NodeAbility, NodeStatic, Scope, gap};
use crate::oracle_node::context::{Lowered, Lowering};

/// "Effects from spells named N count it as a card named N". The spell of
/// that name reads this rule of the card; no name changes.
pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    name: &str,
    for_spells: &str,
) -> Lowered<NodeAbility> {
    if name != for_spells || name.trim().is_empty() {
        return gap(lowering, ability, "card name that counts as another");
    }
    lowering.card_names.insert(name.to_owned());
    let mut scope = Scope::default();
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::CountsAsNamed,
        predicate: Some(ObjectPredicate::CardName(Box::new(
            vizier_content_magic::semantic_descriptor_hash(SemanticNamespace::CardName, name),
        ))),
        inputs: Vec::new(),
    });
    let program = scope.emitter.finish(ProgramKind::ContinuousContribution);
    Ok(NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}
