//! Typed facts for private top-library decisions consumed by deployed actions.
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, CloakProcedure, Operation, RegionKind, ValueType};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

#[derive(Clone, Copy, Debug)]
pub(super) enum Stage {
    Observed { result: u32, look: u16 },
    RandomExile { result: u32, look: u16, count: u16 },
    Cloak { result: u32, look: u16, count: u16 },
}

impl Stage {
    pub(super) fn accepts(self, instruction: &ir::Instruction) -> bool {
        match self {
            Self::Observed { .. } => matches!(
                instruction,
                ir::Instruction::Effect {
                    operation: ir::Operation::WithSelections { .. },
                    ..
                }
            ),
            Self::RandomExile { .. } | Self::Cloak { .. } => matches!(
                instruction,
                ir::Instruction::Effect {
                    operation: ir::Operation::ReorderLibrary { .. },
                    ..
                }
            ),
        }
    }
}

pub(super) fn observe(scope: &mut Scope, player: &ir::PlayerRef, objects: &ir::ObjectSet) -> bool {
    if scope.final_step
        || scope.library_decision.is_some()
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
        || !matches!(scope.resolution, Resolution::Spell | Resolution::Activated)
        || !matches!(player, ir::PlayerRef::AbilityController)
    {
        return false;
    }
    let Ok((ir::PlayerRef::AbilityController, look)) = super::objects::prefix(objects) else {
        return false;
    };
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return false;
    };
    if look > 32 {
        return false;
    }
    scope.library_decision = Some(Stage::Observed { result, look });
    true
}

fn observed(objects: &ir::ObjectSet, result: u32) -> bool {
    matches!(objects, ir::ObjectSet::InZone { zone: ir::EventZone::Library, objects }
        if matches!(objects.as_ref(), ir::ObjectSet::Observed(id) if id.0 == result))
}

pub(super) fn select(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    steps: &[ir::SelectionStep],
    action: &ir::Operation,
) -> Lowered<()> {
    let Some(Stage::Observed { result, look }) = scope.library_decision.take() else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("private library observation"),
        ));
    };
    let [step] = steps else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("one private selection"),
        ));
    };
    if step.binding.0 == u32::MAX
        || scope.result == Some(result)
        || !step.constraints.is_empty()
        || !observed(&step.objects, result)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a choice among observed library cards with this shape"),
        ));
    }
    let selection =
        if let (ir::SelectionChooser::Chance, ir::Count::Exactly(ir::Expr::Constant(count))) =
            (&step.chooser, &step.count)
        {
            u16::try_from(*count)
                .ok()
                .filter(|count| *count > 0 && count.checked_mul(2) == Some(look))
                .map(Selection::Random)
        } else if let (
            ir::SelectionChooser::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            ir::Count::AsManyAsCan(ir::Expr::Constant(count)),
        ) = (&step.chooser, &step.count)
        {
            u16::try_from(*count)
                .ok()
                .filter(|count| *count > 0 && *count <= look)
                .map(Selection::Controller)
        } else {
            None
        };
    let stage = selection
        .and_then(|selection| selected_action(action, step.binding.0, result, look, selection));
    scope.library_decision = Some(stage.ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a prepared library action with this count or chooser"),
        )
    })?);
    Ok(())
}

#[derive(Clone, Copy)]
enum Selection {
    Random(u16),
    Controller(u16),
}

/// Lower the prepared-set consumer against the already validated selection.
fn selected_action(
    action: &ir::Operation,
    binding: u32,
    result: u32,
    look: u16,
    selection: Selection,
) -> Option<Stage> {
    if let ir::Operation::Move {
        objects: ir::ObjectSet::Prepared(selected),
        destination:
            ir::MovementDestination::Exile {
                arrival,
                visibility: ir::ExileVisibility::FaceUp,
            },
        qualifiers,
    } = action
        && let Selection::Random(count) = selection
        && selected.0 == binding
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty()
    {
        return Some(Stage::RandomExile {
            result,
            look,
            count,
        });
    }
    if let ir::Operation::Manifest {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        source: ir::ManifestSource::Cards(ir::ObjectSet::Prepared(selected)),
        cloak: true,
        entry,
    } = action
        && let Selection::Controller(count) = selection
        && selected.0 == binding
        && entry.controller.is_none()
        && !entry.tapped
        && entry.counters.is_empty()
        && entry.states.is_empty()
    {
        return Some(Stage::Cloak {
            result,
            look,
            count,
        });
    }
    None
}

pub(super) fn reorder(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let stage = scope.library_decision.take().ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("private library selection"),
        )
    })?;
    let ir::Operation::ReorderLibrary {
        chooser: ir::PlayerRef::AbilityController,
        library_owner: ir::PlayerRef::AbilityController,
        objects,
        end,
        order,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("private library reorder"),
        ));
    };
    let (result, look, count) = match stage {
        Stage::RandomExile {
            result,
            look,
            count,
        } if matches!(end, ir::SequenceEnd::Top) && matches!(order, ir::CardOrder::Chosen) => {
            (result, look, count)
        }
        Stage::Cloak {
            result,
            look,
            count,
        } if matches!(end, ir::SequenceEnd::Bottom) && matches!(order, ir::CardOrder::Random) => {
            (result, look, count)
        }
        Stage::Observed { .. } | Stage::RandomExile { .. } | Stage::Cloak { .. } => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Slot("private library remainder"),
            ));
        }
    };
    if !scope.final_step || !observed(objects, result) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("private library remainder"),
        ));
    }
    let player = scope.controller();
    match stage {
        Stage::RandomExile { .. } => {
            let library = super::movement::resolve_region(scope, RegionKind::Library, Some(player));
            let exile = super::movement::resolve_region(scope, RegionKind::Exile, None);
            let window = scope.emitter.constant(i64::from(look));
            let amount = scope.emitter.constant(i64::from(count));
            super::operation::apply(
                scope,
                ActionKind::RandomlyExileTopCards,
                vec![player, library, exile, window, amount],
                look,
            );
            super::operation::apply(
                scope,
                ActionKind::ReorderRegionTop,
                vec![player, library, amount],
                count,
            );
        }
        Stage::Cloak { .. } => {
            let cards = scope.emitter.parameter(ValueType::ObjectSet);
            let mode = scope
                .emitter
                .constant(CloakProcedure::InspectedLibraryTop.tag());
            let amount = scope.emitter.constant(i64::from(count));
            let tapped = scope.emitter.register(ValueType::Bool);
            scope.emitter.push(Operation::ConstBool {
                out: tapped,
                value: false,
            });
            for capability in [
                Capability::ZoneMoveProposal,
                Capability::PlayerDecision,
                Capability::RegionQuery,
                Capability::CandidateSelection,
            ] {
                scope.emitter.require(capability);
            }
            super::operation::apply(
                scope,
                ActionKind::Cloak,
                vec![cards, player, mode, amount, tapped],
                look,
            );
            scope.keyword_actions.insert("Cloak");
        }
        Stage::Observed { .. } => unreachable!(),
    }
    Ok(())
}

/// Admission checks the executable operands consumed by the two deployed cursors.
pub(super) fn deployed_program(program: &vizier_rules::Program, resolution: Resolution) -> bool {
    if resolution == Resolution::Spell
        && vizier_content_magic::cloak_program::decode(program)
            .is_some_and(|instruction| instruction.procedure == CloakProcedure::InspectedLibraryTop)
    {
        return true;
    }
    if !matches!(resolution, Resolution::Spell | Resolution::Activated) {
        return false;
    }
    let [player] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(owner),
        },
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ConstInt {
            out: window,
            value: look,
        },
        Operation::ConstInt {
            out: amount,
            value: count,
        },
        Operation::ApplyAction {
            kind: ActionKind::RandomlyExileTopCards,
            inputs: first,
            continuation_slot: None,
            item_bound: bound,
        },
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            inputs: second,
            continuation_slot: Some(0),
            item_bound: remainder,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    player.value_type == ValueType::Player
        && owner == player
        && *count > 0
        && count.checked_mul(2) == Some(*look)
        && *look == i64::from(*bound)
        && *count == i64::from(*remainder)
        && first.as_slice() == [*player, *library, *exile, *window, *amount]
        && second.as_slice() == [*player, *library, *amount]
        && program.captures.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    #[test]
    fn printed_private_library_procedures_decode_from_catalog() {
        let cases = [
            (
                serde_json::json!({"oracle_id":"3a05904d-5439-446d-a2a1-1475c9c7371d","name":"Orcish Librarian","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Orc","oracle_text":"{R}, {T}: Look at the top eight cards of your library. Exile four of them at random, then put the rest on top of your library in any order.","keywords":[],"power":"1","toughness":"1"}),
                false,
            ),
            (
                serde_json::json!({"oracle_id":"94b15f1d-827b-45e9-a684-5d0c52ea0a09","name":"Hide in Plain Sight","layout":"normal","mana_cost":"{3}{G}","type_line":"Sorcery","oracle_text":"Look at the top five cards of your library, cloak two of them, and put the rest on the bottom of your library in a random order. (To cloak a card, put it onto the battlefield face down as a 2/2 creature with ward {2}. Turn it face up any time for its mana cost if it's a creature card.)","keywords":["Cloak"]}),
                true,
            ),
        ];
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        for (source, cloak) in cases {
            let source = serde_json::from_value(source).unwrap();
            let (path, card) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{:?}",
                compiler.audit_nodes(&source)
            );
            let card = card.unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            let program = catalog
                .program(catalog.abilities[0].programs.resolution.unwrap())
                .unwrap();
            if cloak {
                let instruction = vizier_content_magic::cloak_program::decode(program).unwrap();
                assert_eq!(instruction.procedure, CloakProcedure::InspectedLibraryTop);
                assert_eq!(
                    (instruction.bound, instruction.amount, instruction.tapped),
                    (5, 2, false)
                );
            } else {
                let actions: Vec<_> = program
                    .operations
                    .iter()
                    .filter_map(|operation| {
                        if let Operation::ApplyAction {
                            kind,
                            inputs,
                            item_bound,
                            continuation_slot,
                        } = operation
                        {
                            Some((*kind, inputs.len(), *item_bound, *continuation_slot))
                        } else {
                            None
                        }
                    })
                    .collect();
                assert_eq!(
                    actions,
                    [
                        (ActionKind::RandomlyExileTopCards, 5, 8, None),
                        (ActionKind::ReorderRegionTop, 3, 4, Some(0))
                    ]
                );
            }
        }
    }

    #[test]
    fn private_library_selection_refuses_mismatched_binding_and_remainder() {
        let operation: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"WithSelections","args":{
            "steps":[{"binding":1,"chooser":"Chance","constraints":[],"count":{"Exactly":{"kind":"Constant","args":4}},"objects":{"kind":"InZone","args":{"objects":{"kind":"Observed","args":0},"zone":"Library"}}}],
            "action":{"kind":"Move","args":{"objects":{"kind":"Prepared","args":2},"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"qualifiers":[]}}
        }})).unwrap();
        let ir::Operation::WithSelections { steps, action } = &operation else {
            panic!("selection");
        };
        let mut scope = Scope {
            library_decision: Some(Stage::Observed { result: 0, look: 8 }),
            result: Some(1),
            ..Scope::default()
        };
        assert!(
            select(
                &mut Lowering::default(),
                &mut scope,
                &operation,
                steps,
                action
            )
            .is_err()
        );
        let reorder_operation: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"ReorderLibrary","args":{"chooser":{"kind":"AbilityController"},"library_owner":{"kind":"AbilityController"},"objects":{"kind":"InZone","args":{"objects":{"kind":"Observed","args":3},"zone":"Library"}},"end":"Top","order":"Chosen"}})).unwrap();
        scope.library_decision = Some(Stage::RandomExile {
            result: 0,
            look: 8,
            count: 4,
        });
        scope.final_step = true;
        assert!(reorder(&mut Lowering::default(), &mut scope, &reorder_operation).is_err());
    }
}
