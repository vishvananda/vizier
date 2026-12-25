//! Typed receipts for the deployed named-library consultation action.
use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, DecisionKind, MAXIMUM_BOUNDED_ITEMS, Operation, SelectorKind, ValueType,
};

#[derive(Debug)]
pub(super) enum Stage {
    Named,
    Exiled(u32),
    Revealed {
        count: u32,
        result: u32,
    },
    /// `taken` is the move that put the found card into the hand.
    Collected {
        count: u32,
        result: u32,
        taken: u32,
    },
}

pub(super) fn start(scope: &mut Scope, op: &ir::Operation) -> bool {
    let ir::Operation::ChooseValue {
        choosers,
        kind,
        terms,
    } = op
    else {
        return false;
    };
    if scope.resolution != Resolution::Spell
        || scope.bindings.announces()
        || !scope.emitter.body_is_empty()
        || !scope.whole_step
        || scope.consultation.is_some()
        || scope.final_step
        || !super::chosen::public_controller(choosers, terms)
        || terms.ordered
        || !super::chosen::exactly(terms, 1)
        || *kind != ir::ValueKind::CardName
        || !matches!(terms.options.as_slice(), [ir::Operand::Term { family, form, operands }] if family == "CardsInOracle" && form == "AnyOracleCard" && operands.is_empty())
    {
        return false;
    }
    scope.consultation = Some(Stage::Named);
    true
}

fn named(set: &ir::ObjectSet, result: u32) -> bool {
    matches!(set, ir::ObjectSet::Matching { objects, filter: ir::ObjectFilter::Chosen(ir::ValueKind::CardName) }
        if matches!(objects.as_ref(), ir::ObjectSet::Observed(id) if id.0 == result))
}

/// The cards that the move `taken` took: "all other cards" leaves them out.
fn moved(set: &ir::ObjectSet, taken: u32) -> bool {
    matches!(set, ir::ObjectSet::Union(sets)
        if matches!(sets.as_slice(), [ir::ObjectSet::Transition { result, phase: ir::ObjectPhase::Before }] if result.0 == taken))
}

pub(super) fn step(lowering: &mut Lowering, scope: &mut Scope, op: &ir::Operation) -> Lowered<()> {
    use ir::{
        EventZone, Expr, MovementDestination as D, ObjectFilter as F, ObjectKind, ObjectSet as S,
        Operation as O, PlayerRef as P, PlayerSet, SequenceEnd, ValueKind, ZoneScope,
    };
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Operation",
            op,
            NodeCapability::Binding("named library consultation operand"),
        )
    };
    let stage = scope.consultation.take().ok_or_else(|| invalid(lowering))?;
    match stage {
        Stage::Named => {
            let O::Move {
                objects:
                    S::Take {
                        objects,
                        count: Expr::Constant(count),
                        from: SequenceEnd::Top,
                    },
                destination:
                    D::Exile {
                        visibility: ir::ExileVisibility::FaceUp,
                        arrival,
                    },
                qualifiers,
            } = op
            else {
                // Only a consultation reads the chosen name. No register
                // holds it for another instruction.
                return Err(lowering.refuse(
                    "Operation",
                    op,
                    NodeCapability::Engine("card name chosen for an instruction after its choice"),
                ));
            };
            if !qualifiers.is_empty()
                || !arrival.counters.is_empty()
                || !arrival.states.is_empty()
                || !matches!(
                    objects.as_ref(),
                    S::Zone {
                        scope: ZoneScope::Players {
                            players: PlayerSet::One(P::AbilityController),
                            zone: EventZone::Library
                        },
                        kind: ObjectKind::Card,
                        filter: F::Any
                    }
                )
            {
                return Err(invalid(lowering));
            }
            let count = u32::try_from(*count).map_err(|_| invalid(lowering))?;
            scope.consultation = Some(Stage::Exiled(count));
        }
        Stage::Exiled(count) => {
            if !matches!(
                op,
                O::RevealUntil {
                    library: P::AbilityController,
                    filter: F::Chosen(ValueKind::CardName),
                    count: Expr::Constant(1),
                    at_most: None
                }
            ) {
                return Err(invalid(lowering));
            }
            let result = scope
                .result
                .filter(|id| *id != u32::MAX)
                .ok_or_else(|| invalid(lowering))?;
            scope.consultation = Some(Stage::Revealed { count, result });
        }
        Stage::Revealed { count, result } => {
            let O::Move {
                objects,
                destination: D::OwnersHand(arrival),
                qualifiers,
            } = op
            else {
                return Err(invalid(lowering));
            };
            if !named(objects, result)
                || !qualifiers.is_empty()
                || !arrival.counters.is_empty()
                || !arrival.states.is_empty()
            {
                return Err(invalid(lowering));
            }
            let taken = scope
                .result
                .filter(|id| *id != u32::MAX)
                .ok_or_else(|| invalid(lowering))?;
            scope.consultation = Some(Stage::Collected {
                count,
                result,
                taken,
            });
        }
        Stage::Collected {
            count,
            result,
            taken,
        } => {
            let O::Move {
                objects:
                    S::InZone {
                        objects,
                        zone: EventZone::Library,
                    },
                destination:
                    D::Exile {
                        visibility: ir::ExileVisibility::FaceUp,
                        arrival,
                    },
                qualifiers,
            } = op
            else {
                return Err(invalid(lowering));
            };
            if !scope.final_step
                || !qualifiers.is_empty()
                || !arrival.counters.is_empty()
                || !arrival.states.is_empty()
                || !matches!(objects.as_ref(), S::Difference { objects, excluding } if matches!(objects.as_ref(), S::Observed(id) if id.0 == result) && moved(excluding, taken))
            {
                return Err(invalid(lowering));
            }
            let player = scope.controller();
            let options = scope.emitter.register(ValueType::DecisionOptionSet);
            let choice = scope.emitter.register(ValueType::CardName);
            let number = scope.emitter.register(ValueType::Int);
            for capability in [
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::ZoneMoveProposal,
                Capability::RevealProposal,
                Capability::CoreAction(ActionKind::ConsultLibraryForNamedCard),
            ] {
                scope.emitter.require(capability);
            }
            scope.emitter.push(Operation::Select {
                out: options,
                selector: SelectorKind::CardNameOptions,
                inputs: vec![],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            let continuation_slot = scope.emitter.continuation();
            scope.emitter.push(Operation::Choose {
                out: choice,
                player,
                options,
                kind: DecisionKind::NameCard,
                continuation_slot,
                maximum: 1,
            });
            scope.emitter.push(Operation::ConstInt {
                out: number,
                value: i64::from(count),
            });
            scope.emitter.push(Operation::ApplyAction {
                kind: ActionKind::ConsultLibraryForNamedCard,
                inputs: vec![player, choice, number],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            });
        }
    }
    Ok(())
}

/// The runtime resumes the name decision only for this complete data flow.
pub(super) fn deployed(program: &vizier_rules::Program) -> bool {
    let [player] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::Select {
            out: options,
            selector: SelectorKind::CardNameOptions,
            inputs: option_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Choose {
            out: choice,
            player: chooser,
            options: selected,
            kind: DecisionKind::NameCard,
            continuation_slot: 0,
            maximum: 1,
        },
        Operation::ConstInt { out: count, value },
        Operation::ApplyAction {
            kind: ActionKind::ConsultLibraryForNamedCard,
            inputs,
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == vizier_rules::ProgramKind::Resolution
        && program.captures.is_empty()
        && player.value_type == ValueType::Player
        && options.value_type == ValueType::DecisionOptionSet
        && choice.value_type == ValueType::CardName
        && count.value_type == ValueType::Int
        && option_inputs.is_empty()
        && chooser == player
        && selected == options
        && *value >= 0
        && inputs.as_slice() == [*player, *choice, *count]
}

#[cfg(test)]
mod tests {
    use super::super::bindings::{Extent, Scope};
    use super::*;
    use vizier_rules::{ActionKind, DecisionKind, Operation};

    fn instructions() -> serde_json::Value {
        serde_json::json!([
            {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"ChooseValue","args":{"choosers":{"kind":"One","args":{"kind":"AbilityController"}},"kind":"CardName","terms":{"count":{"Exactly":{"kind":"Constant","args":1}},"except":[],"options":[{"kind":"Term","args":{"family":"CardsInOracle","form":"AnyOracleCard","operands":[]}}],"ordered":false,"random":false,"secret":false,"unchosen":false}}}}},
            {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"Move","args":{"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"objects":{"kind":"Take","args":{"count":{"kind":"Constant","args":6},"from":"Top","objects":{"kind":"Zone","args":{"filter":{"kind":"Any"},"kind":"Card","scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Library"}}}}}},"qualifiers":[]}}}},
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"RevealUntil","args":{"at_most":null,"count":{"kind":"Constant","args":1},"filter":{"kind":"Chosen","args":"CardName"},"library":{"kind":"AbilityController"}}}}},
            {"kind":"Effect","args":{"result":1,"operation":{"kind":"Move","args":{"destination":{"OwnersHand":{"counters":[],"states":[]}},"objects":{"kind":"Matching","args":{"filter":{"kind":"Chosen","args":"CardName"},"objects":{"kind":"Observed","args":0}}},"qualifiers":[]}}}},
            {"kind":"Effect","args":{"result":4_294_967_292_u32,"operation":{"kind":"Move","args":{"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"objects":{"kind":"InZone","args":{"objects":{"kind":"Difference","args":{"excluding":{"kind":"Union","args":[{"kind":"Transition","args":{"phase":"Before","result":1}}]},"objects":{"kind":"Observed","args":0}}},"zone":"Library"}},"qualifiers":[]}}}}
        ])
    }

    fn lower(value: serde_json::Value) -> bool {
        let instructions = serde_json::from_value(value).unwrap();
        let program = ir::Program { instructions };
        let mut scope = Scope {
            resolution: Resolution::Spell,
            extent: Extent::Whole,
            ..Scope::default()
        };
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_ok()
    }

    #[test]
    fn consultation_receipts_refuse_wrong_observation_predicate_and_zone() {
        assert!(lower(instructions()));
        let mut bad = instructions();
        bad[3]["args"]["operation"]["args"]["objects"]["args"]["objects"]["args"] = 1.into();
        assert!(!lower(bad));
        let mut bad = instructions();
        bad[4]["args"]["operation"]["args"]["objects"]["args"]["zone"] = "Graveyard".into();
        assert!(!lower(bad));
        let mut bad = instructions();
        bad[4]["args"]["operation"]["args"]["objects"]["args"]["objects"]["args"]["excluding"]["args"]
            [0]["args"]["result"] = 0.into();
        assert!(!lower(bad));
        let mut bad = instructions();
        bad.as_array_mut().unwrap().pop();
        assert!(!lower(bad));
    }

    #[test]
    fn consultation_compiles_to_the_named_action_and_catalog() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "9a1412db-45ad-46ea-8f12-a85d203113d8",
            "name": "Demonic Consultation", "layout": "normal", "mana_cost": "{B}",
            "type_line": "Instant", "oracle_text": "Choose a card name. Exile the top six cards of your library, then reveal cards from the top of your library until you reveal a card with the chosen name. Put that card into your hand and exile all other cards revealed this way.", "keywords": []
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            super::super::CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        let [
            Operation::Select { out: options, .. },
            Operation::Choose {
                out: name,
                player,
                options: chosen_options,
                kind: DecisionKind::NameCard,
                ..
            },
            Operation::ConstInt {
                out: count,
                value: 6,
            },
            Operation::ApplyAction {
                kind: ActionKind::ConsultLibraryForNamedCard,
                inputs,
                ..
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("unexpected program: {program:?}")
        };
        assert_eq!(options, chosen_options);
        assert_eq!(inputs.as_slice(), &[*player, *name, *count]);
        vizier_rules::verify(program, &vizier_rules::NativeRegistry::default()).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
