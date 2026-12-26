//! Face-down operations bind an ordered library prefix to its owner.
use super::{
    bindings::Scope,
    context::{Lowered, Lowering, NodeCapability},
    movement, objects,
    operation::apply,
    players, values,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, RegionKind};

pub(crate) fn manifest_library_top(operation: &ir::Operation, cloaks: bool) -> Option<u16> {
    use ir::{Expr::Constant, PlayerRef::AbilityController, PlayerSet};
    let ir::Operation::Manifest {
        actor: PlayerSet::One(AbilityController),
        source:
            ir::ManifestSource::TopOfLibrary {
                player: AbilityController,
                count: Constant(count),
            },
        cloak,
        entry,
    } = operation
    else {
        return None;
    };
    if *cloak != cloaks
        || entry.controller.is_some()
        || entry.tapped
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
        || !(1..=32).contains(count)
    {
        return None;
    }
    u16::try_from(*count).ok()
}

pub(super) fn manifest(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    cloak: bool,
) -> Lowered<()> {
    if scope.cloak_disguise_pile.is_some() {
        return super::cloak::finish(lowering, scope, operation);
    }
    if let Some((moved, count, target)) = scope.cloak_target_pile {
        if scope.final_step
            && cloak
            && matches!(operation, ir::Operation::Manifest {
                actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                source: ir::ManifestSource::Cards(ir::ObjectSet::TransitionWhere {
                    result, phase: ir::ObjectPhase::After, from: None, to: Some(ir::EventZone::Exile)
                }), entry, ..
            } if result.0 == moved && entry.controller.is_none() && entry.tapped
                && entry.counters.is_empty() && entry.states.is_empty())
            && scope
                .emitter
                .cloak_target_pile(target, target_pile_program(count))
        {
            scope.cloak_target_pile = None;
            scope.keyword_actions.insert("Cloak");
            return Ok(());
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("cloak pile arrival"),
        ));
    }
    if let ir::Operation::Manifest {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        source: ir::ManifestSource::Cards(ir::ObjectSet::Prepared(binding)),
        entry,
        ..
    } = operation
        && scope.face_down_hand == Some(binding.0)
        && entry.controller.is_none()
        && !entry.tapped
        && entry.counters.is_empty()
        && entry.states.is_empty()
        && cloak
        && scope.extent == super::bindings::Extent::Whole
        && scope.emitter.body_is_empty()
    {
        use vizier_rules::ValueType;
        let instruction = crate::ability_spec::CloakSpec::Cards {
            source: crate::ability_spec::ManifestSource::Hand,
            count: 1,
        };
        let program = crate::compiler_cloak::program(&instruction, crate::AbilityKind::Activated)
            .ok_or_else(|| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("cloak that is not the whole resolution"),
            )
        })?;
        scope.emitter.parameter(ValueType::Player);
        scope.emitter.parameter(ValueType::ObjectSet);
        if !scope.emitter.emit_sole_program(program) {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("cloak that is not the whole resolution"),
            ));
        }
        // CloakProcedure::Hand owns the private choice when the selected
        // mode resolves, including the empty-hand case.
        scope.face_down_hand = None;
        scope.keyword_actions.insert("Cloak");
        return Ok(());
    }
    if !cloak {
        return manifest_top(lowering, scope, operation);
    }
    let count = manifest_library_top(operation, cloak).ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine(face_down_gap(operation)),
        )
    })?;
    // The shared program names the controller as its only parameter.
    scope.controller();
    let instruction = crate::ability_spec::CloakSpec::Cards {
        source: crate::ability_spec::ManifestSource::LibraryTop,
        count,
    };
    let program = crate::compiler_cloak::program(&instruction, crate::AbilityKind::Spell);
    if !program.is_some_and(|program| scope.emitter.emit_sole_program(program)) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("cloak that is not the whole resolution"),
        ));
    }
    scope.keyword_actions.insert("Cloak");
    Ok(())
}

/// A player manifests the top cards of a library, their own or another
/// player's (rule 701.40a). The cards enter under the control of the player
/// who manifests them, and only that player may look at them (rule 708.5).
fn manifest_top(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::Manifest {
        actor: ir::PlayerSet::One(actor),
        source: ir::ManifestSource::TopOfLibrary { player, count },
        cloak: false,
        entry,
    } = operation
    else {
        return Err(refuse_face_down(lowering, operation));
    };
    if entry.controller.is_some()
        || entry.tapped
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
    {
        return Err(refuse_face_down(lowering, operation));
    }
    let manifester = lowering.field("actor", |lowering| {
        players::lower_player(lowering, scope, actor)
    })?;
    let owner = if players::same_player(actor, player) {
        manifester
    } else {
        lowering.field("source", |lowering| {
            players::lower_player(lowering, scope, player)
        })?
    };
    let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let (amount, bound) = if let ir::Expr::Constant(count) = count {
        let Some(bound) = u16::try_from(*count)
            .ok()
            .filter(|count| (1..=MANIFEST_LIMIT).contains(count))
        else {
            return Err(refuse_face_down(lowering, operation));
        };
        (scope.emitter.constant(i64::from(bound)), bound)
    } else {
        (values::nonnegative(lowering, scope, count)?, MANIFEST_LIMIT)
    };
    let cards = objects::top_cards(scope, library, amount, bound);
    apply(
        scope,
        ActionKind::ManifestCards,
        vec![cards, manifester],
        bound,
    );
    scope.keyword_actions.insert("Manifest");
    Ok(())
}

/// The most cards that one face-down entry moves.
const MANIFEST_LIMIT: u16 = 32;

fn refuse_face_down(lowering: &mut Lowering, operation: &ir::Operation) -> super::context::Refused {
    lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine(face_down_gap(operation)),
    )
}

/// What the engine or its bindings lack for a manifest or cloak form.
fn face_down_gap(operation: &ir::Operation) -> &'static str {
    let ir::Operation::Manifest { source, entry, .. } = operation else {
        return "face-down entry of this form";
    };
    match source {
        ir::ManifestSource::Cards(..) => {
            "face-down entry of the cards that an earlier instruction moved"
        }
        ir::ManifestSource::TopOfLibrary { .. } => {
            if entry.controller.is_some()
                || entry.tapped
                || !entry.counters.is_empty()
                || !entry.states.is_empty()
            {
                "face-down entry that is tapped, holds counters or changes controller"
            } else {
                "cloak of another library, or of a computed number of cards"
            }
        }
    }
}

/// The deployed cloak procedure takes one target and a library prefix,
/// retaining its own shuffled pile and the successors of the exile move.
fn target_pile_program(count: u16) -> vizier_rules::Program {
    use std::collections::BTreeSet;
    use vizier_rules::{
        Capability, CloakProcedure, Operation as Op, Program, ProgramKind, QueryKind, Register,
        ValueType,
    };
    let player = Register::new(0, ValueType::Player);
    let cards = Register::new(1, ValueType::ObjectSet);
    let target = Register::new(2, ValueType::Target);
    let mode = Register::new(5, ValueType::Int);
    let amount = Register::new(6, ValueType::Int);
    let tapped = Register::new(7, ValueType::Bool);
    let object = Register::new(8, ValueType::Object);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::Cloak),
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::TargetValidation,
            Capability::StateQuery,
        ]),
        operations: vec![
            Op::ValidateTarget {
                target,
                target_spec: 1,
            },
            Op::Query {
                out: object,
                kind: QueryKind::TargetObject,
                inputs: vec![target],
            },
            Op::AsObjectSet {
                out: cards,
                input: object,
            },
            Op::ConstInt {
                out: mode,
                value: CloakProcedure::TargetAndLibrary.tag(),
            },
            Op::ConstInt {
                out: amount,
                value: i64::from(count),
            },
            Op::ConstBool {
                out: tapped,
                value: true,
            },
            Op::ApplyAction {
                kind: ActionKind::Cloak,
                inputs: vec![cards, player, mode, amount, tapped],
                continuation_slot: Some(0),
                item_bound: count + 1,
            },
            Op::Return,
        ],
    }
}

pub(crate) fn face_down_from_hand(operation: &ir::Operation, cloaks: bool) -> Option<()> {
    use ir::{
        EventZone, Expr::Constant, ObjectFilter, ObjectKind, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One, ZoneScope,
    };
    let Operation::WithSelections { steps, action } = operation else {
        return None;
    };
    let [
        ir::SelectionStep {
            binding,
            chooser: ir::SelectionChooser::Players(One(AbilityController)),
            constraints,
            count: ir::Count::Exactly(Constant(1)),
            objects:
                ObjectSet::Zone {
                    scope:
                        ZoneScope::Players {
                            zone: EventZone::Hand,
                            players: One(AbilityController),
                        },
                    kind: ObjectKind::Card,
                    filter: ObjectFilter::Any,
                },
        },
    ] = steps.as_slice()
    else {
        return None;
    };
    let Operation::Manifest {
        actor: One(AbilityController),
        cloak,
        source: ir::ManifestSource::Cards(ObjectSet::Prepared(prepared)),
        entry,
    } = action.as_ref()
    else {
        return None;
    };
    (*cloak == cloaks
        && binding.0 != u32::MAX
        && binding.0 == prepared.0
        && constraints.is_empty()
        && entry.controller.is_none()
        && !entry.tapped
        && entry.counters.is_empty()
        && entry.states.is_empty())
    .then_some(())
}

/// Rule 608.2d. A private choice from hand is made at resolution,
/// before the action consumes the one selected object.
pub(super) fn selected_hand(program: &ir::Program) -> Option<super::NodeBody> {
    use crate::ability_spec::{CloakSpec, ManifestSource};
    use vizier_rules::{ProgramKind, ValueType};
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    let cloak = face_down_from_hand(operation, true).is_some();
    if !cloak {
        face_down_from_hand(operation, false)?;
    }
    let source = ManifestSource::Hand;
    let code = if cloak {
        crate::compiler_cloak::program(
            &CloakSpec::Cards { source, count: 1 },
            crate::AbilityKind::Activated,
        )?
    } else {
        let mut scope = Scope::default();
        let controller = scope.controller();
        let selection = scope.emitter.parameter(ValueType::ObjectSet);
        apply(
            &mut scope,
            ActionKind::ManifestCards,
            vec![selection, controller],
            1,
        );
        scope.emitter.finish(ProgramKind::Resolution)
    };
    let mut body = super::NodeBody::from_program(code);
    body.object_choice = crate::compiler_manifest::choice(source);
    body.keyword_actions
        .insert(if cloak { "Cloak" } else { "Manifest" });
    Some(body)
}

#[cfg(test)]
mod pile_tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    #[test]
    fn cloak_target_pile_compiles_and_decodes_in_catalog() {
        use vizier_content_magic::{TargetObjectDomain, TargetPredicate, TargetPredicateInput};
        use vizier_rules::ObjectPredicate as P;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"bac0fcee-9c1a-46b7-86c8-ffbfcc1e96de",
            "name":"Become Anonymous", "layout":"normal", "mana_cost":"{2}{U}{U}",
            "type_line":"Instant", "keywords":["Cloak"],
            "oracle_text":"Exile target nontoken creature you own and the top two cards of your library in a face-down pile, shuffle that pile, then cloak those cards. They enter tapped. (To cloak a card, put it onto the battlefield face down as a 2/2 creature with ward {2}. Turn it face up any time for its mana cost if it's a creature card.)"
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
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = &catalog.abilities[0];
        assert_eq!(ability.targets.len(), 1);
        assert_eq!(
            ability.targets[0].predicate,
            TargetPredicate::ObjectMatching {
                domain: TargetObjectDomain::Permanent,
                predicate: P::All(vec![
                    P::CardTypes(crate::PermanentType::Creature.runtime_bit()),
                    P::OwnedBy(0),
                    P::Not(Box::new(P::Token)),
                ]),
                inputs: vec![TargetPredicateInput::Controller],
            }
        );
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        let cloak = vizier_content_magic::cloak_program::decode(program).unwrap();
        assert_eq!(
            cloak.procedure,
            vizier_rules::CloakProcedure::TargetAndLibrary
        );
        assert_eq!((cloak.amount, cloak.bound, cloak.tapped), (2, 3, true));
    }

    #[test]
    fn cloak_pile_requires_the_matching_arrival_receipt() {
        use vizier_rules::{Capability, Operation, ValueType};
        let mut scope = Scope {
            resolution: super::super::bindings::Resolution::Spell,
            extent: super::super::bindings::Extent::Step,
            result: Some(7),
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
        scope.emitter.begin_body();
        let objects: ir::ObjectSet = serde_json::from_value(serde_json::json!({"kind":"Union","args":[
            {"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
            {"kind":"Take","args":{"count":{"kind":"Constant","args":2},"from":"Top",
                "objects":{"kind":"Zone","args":{"scope":{"Players":{"zone":"Library","players":{"kind":"One","args":{"kind":"AbilityController"}}}},"kind":"Card","filter":{"kind":"Any"}}}}}
        ]})).unwrap();
        let destination: ir::MovementDestination = serde_json::from_value(serde_json::json!({
            "Exile":{"visibility":"FaceDown","arrival":{"counters":[],"states":[{"ExilePile":{"shuffled":true}}]}}
        })).unwrap();
        assert!(movement::bind_cloak_target_pile(
            &mut scope,
            &objects,
            &destination,
            &[]
        ));
        scope.final_step = true;
        let wrong: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"Manifest","args":{
            "actor":{"kind":"One","args":{"kind":"AbilityController"}}, "cloak":true,
            "entry":{"controller":null,"counters":[],"states":[],"tapped":true},
            "source":{"Cards":{"kind":"TransitionWhere","args":{"result":8,"phase":"After","from":null,"to":"Exile"}}}
        }})).unwrap();
        assert!(manifest(&mut Lowering::default(), &mut scope, &wrong, true).is_err());
    }
}
