//! Bind the separate choice, exile and arrival operands of a concealed pile.
use super::{
    bindings::Scope,
    context::{Lowered, Lowering, NodeCapability},
    objects::Objects,
    operation::apply,
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, CloakProcedure, MAXIMUM_BOUNDED_ITEMS, Operation, Register, ValueType,
};

#[derive(Clone, Copy, Debug)]
pub(super) enum Pile {
    Chosen(u32),
    Exiled(u32),
    /// The set of a move into a shuffled face-down pile that is manifested.
    Manifest(u32, Register),
}
impl Pile {
    pub(super) fn accepts(self, instruction: &ir::Instruction) -> bool {
        match self {
            Self::Chosen(_) => matches!(
                instruction,
                ir::Instruction::Effect {
                    operation: ir::Operation::Move { .. },
                    ..
                }
            ),
            Self::Exiled(_) | Self::Manifest(..) => matches!(
                instruction,
                ir::Instruction::Effect {
                    operation: ir::Operation::Manifest { .. },
                    ..
                }
            ),
        }
    }
}

pub(super) fn bind_choice(scope: &mut Scope, operation: &ir::Operation) -> bool {
    use ir::{ObjectFilter as F, PlayerRef::AbilityController};
    let ir::Operation::ChooseObjects {
        player: AbilityController,
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: F::AllOf(filters),
            },
        count: ir::Count::AnyNumber,
        constraints,
    } = operation
    else {
        return false;
    };
    if !(scope.spell_mode || scope.resolution == super::bindings::Resolution::Spell)
        || !scope.emitter.body_is_empty() || scope.cloak_disguise_pile.is_some()
        || !constraints.is_empty() || filters.len() != 4
        || !filters.iter().any(|f| matches!(f, F::CardType(CardType::Creature)))
        || !filters.iter().any(|f| matches!(f, F::HasKeywordFamily(ir::KeywordFamily::Disguise)))
        || !filters.iter().any(|f| matches!(f, F::Not(inner) if matches!(inner.as_ref(), F::State(ir::ObjectState::FaceDown))))
        || !filters.iter().any(|f| matches!(f, F::ControlledBy(ir::PlayerSet::One(AbilityController))))
    { return false; }
    let Some(result) = scope.result.filter(|id| *id != u32::MAX) else {
        return false;
    };
    scope.cloak_disguise_pile = Some(Pile::Chosen(result));
    true
}

pub(super) fn bind_move(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> bool {
    let Some(Pile::Chosen(chosen)) = scope.cloak_disguise_pile else {
        return false;
    };
    if !matches!(objects, ir::ObjectSet::Selected(id) if id.0 == chosen)
        || !matches!(destination, ir::MovementDestination::Exile { visibility: ir::ExileVisibility::FaceDown, arrival } if arrival.counters.is_empty() && matches!(arrival.states.as_slice(), [ir::ExileState::ExilePile { shuffled: true }]))
        || !qualifiers.is_empty()
    {
        return false;
    }
    let Some(result) = scope.result.filter(|id| *id != u32::MAX) else {
        return false;
    };
    scope.cloak_disguise_pile = Some(Pile::Exiled(result));
    true
}

/// Whether this destination is a shuffled face-down exile pile and no more.
fn shuffled_pile(destination: &ir::MovementDestination) -> bool {
    matches!(destination, ir::MovementDestination::Exile { visibility: ir::ExileVisibility::FaceDown, arrival } if arrival.counters.is_empty() && matches!(arrival.states.as_slice(), [ir::ExileState::ExilePile { shuffled: true }]))
}

/// Keep the set of a move into a shuffled pile for the manifest that follows.
/// The engine moves, shuffles and manifests in one action.
pub(super) fn manifest_pile(
    scope: &mut Scope,
    objects: &Objects,
    destination: &ir::MovementDestination,
) -> bool {
    let Objects::Set(set, _) = objects else {
        return false;
    };
    let Some(result) = scope.result.filter(|id| *id != u32::MAX) else {
        return false;
    };
    if scope.cloak_disguise_pile.is_some() || !shuffled_pile(destination) {
        return false;
    }
    scope.cloak_disguise_pile = Some(Pile::Manifest(result, *set));
    true
}

fn finish_manifest(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (moved, cards): (u32, Register),
) -> Lowered<()> {
    let valid = matches!(operation, ir::Operation::Manifest {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            source: ir::ManifestSource::Cards(ir::ObjectSet::Transition { result, phase: ir::ObjectPhase::After }),
            cloak: false, entry,
        } if result.0 == moved && entry.controller.is_none() && !entry.tapped && entry.counters.is_empty() && entry.states.is_empty());
    if !valid || !scope.final_step {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("manifest pile arrival"),
        ));
    }
    // The engine resolves the pile as the one effect of its program.
    if !scope.emitter.changes_nothing_yet() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a manifested pile after another action"),
        ));
    }
    let player = scope.controller();
    emit(scope, player, cards, CloakProcedure::ManifestPile);
    scope.keyword_actions.insert("Manifest");
    Ok(())
}

fn emit(scope: &mut Scope, player: Register, cards: Register, procedure: CloakProcedure) {
    let mode = scope.emitter.constant(procedure.tag());
    let amount = scope.emitter.constant(0);
    let tapped = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: tapped,
        value: false,
    });
    apply(
        scope,
        ActionKind::Cloak,
        vec![cards, player, mode, amount, tapped],
        MAXIMUM_BOUNDED_ITEMS,
    );
    scope.cloak_disguise_pile = None;
}

pub(super) fn finish(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if let Some(Pile::Manifest(moved, cards)) = scope.cloak_disguise_pile {
        return finish_manifest(lowering, scope, operation, (moved, cards));
    }
    let valid = matches!((scope.cloak_disguise_pile, operation),
        (Some(Pile::Exiled(moved)), ir::Operation::Manifest {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            source: ir::ManifestSource::Cards(ir::ObjectSet::TransitionWhere { result, phase: ir::ObjectPhase::After, from: Some(ir::EventZone::Battlefield), to: Some(ir::EventZone::Exile) }),
            cloak: true, entry,
        }) if result.0 == moved && entry.controller.is_none() && !entry.tapped && entry.counters.is_empty() && entry.states.is_empty());
    if !valid || !scope.final_step || !scope.emitter.body_is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("cloak disguise pile arrival"),
        ));
    }
    // The player is the first parameter of this procedure.
    let player = scope.controller();
    let cards = scope.emitter.parameter(ValueType::ObjectSet);
    emit(scope, player, cards, CloakProcedure::DisguiseSubset);
    scope.keyword_actions.insert("Cloak");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use serde_json::json;

    #[test]
    fn expose_the_culprit_modes_compile_to_typed_programs() {
        let source: crate::CardSource = serde_json::from_value(json!({
            "oracle_id":"4f7e4aff-ef68-44fe-a0dc-b9ab0ecd7146",
            "name":"Expose the Culprit", "layout":"normal", "mana_cost":"{1}{R}",
            "type_line":"Instant", "keywords":["Cloak"],
            "oracle_text":"Choose one or both —\n• Turn target face-down creature face up.\n• Exile any number of face-up creatures you control with disguise in a face-down pile, shuffle that pile, then cloak them. (To cloak a card, put it onto the battlefield face down as a 2/2 creature with ward {2}. Turn it face up any time for its mana cost if it's a creature card.)"
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.modes.len(), 2);
        assert_eq!(ability.modes[0].targets.len(), 1);
        assert_eq!(
            (
                ability.modes[0].targets[0].minimum,
                ability.modes[0].targets[0].maximum
            ),
            (1, 1)
        );
        assert!(
            ability.modes[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::TurnSourceFaceUp, inputs, item_bound: 1, .. }
                if inputs.len() == 1 && inputs[0].value_type == ValueType::Target))
        );
        let first = &ability.modes[0].program;
        let validated = first
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                } = op
                {
                    Some(*target)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(first.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::TurnSourceFaceUp, inputs, .. } if inputs.as_slice() == [validated])));
        let pile = vizier_content_magic::cloak_program::decode(&ability.modes[1].program).unwrap();
        assert_eq!(pile.procedure, CloakProcedure::DisguiseSubset);
        assert_eq!(
            (pile.amount, pile.bound, pile.tapped),
            (0, MAXIMUM_BOUNDED_ITEMS, false)
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn disguise_pile_refuses_wrong_receipts_and_arrival() {
        let choice: ir::Operation = serde_json::from_value(json!({"kind":"ChooseObjects","args":{
            "player":{"kind":"AbilityController"}, "count":"AnyNumber", "constraints":[],
            "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},{"kind":"HasKeywordFamily","args":"Disguise"},
                {"kind":"Not","args":{"kind":"State","args":"FaceDown"}},
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
            ]}}}
        }})).unwrap();
        let mut scope = Scope {
            spell_mode: true,
            result: Some(5),
            ..Scope::default()
        };
        assert!(bind_choice(&mut scope, &choice));
        let objects: ir::ObjectSet =
            serde_json::from_value(json!({"kind":"Selected","args":6})).unwrap();
        let destination: ir::MovementDestination = serde_json::from_value(json!({"Exile":{"visibility":"FaceDown","arrival":{"counters":[],"states":[{"ExilePile":{"shuffled":true}}]}}})).unwrap();
        assert!(!bind_move(&mut scope, &objects, &destination, &[]));
        let objects: ir::ObjectSet =
            serde_json::from_value(json!({"kind":"Selected","args":5})).unwrap();
        scope.result = Some(7);
        assert!(bind_move(&mut scope, &objects, &destination, &[]));
        scope.final_step = true;
        let wrong: ir::Operation = serde_json::from_value(json!({"kind":"Manifest","args":{
            "actor":{"kind":"One","args":{"kind":"AbilityController"}},"cloak":true,
            "entry":{"controller":null,"counters":[],"states":[],"tapped":false},
            "source":{"Cards":{"kind":"TransitionWhere","args":{"result":8,"phase":"After","from":"Battlefield","to":"Exile"}}}
        }})).unwrap();
        assert!(finish(&mut Lowering::default(), &mut scope, &wrong).is_err());
    }
}
