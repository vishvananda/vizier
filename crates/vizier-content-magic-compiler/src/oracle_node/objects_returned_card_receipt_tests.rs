use super::*;
use vizier_rules::{Capability, Operation, ProgramKind, ProposalKind, ValueType};

fn pending() -> Scope {
    let mut scope = Scope::default();
    let target = scope.emitter.parameter(ValueType::Target);
    let region = scope.emitter.parameter(ValueType::Region);
    let controller = scope.emitter.parameter(ValueType::Player);
    scope.bindings.controller_graveyard_targets.insert(target);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.begin_body();
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs: vec![target, region, controller],
    });
    assert!(scope.emitter.remember_move(7));
    scope.battlefield_transition_producers.insert(7, target);
    scope
}

fn recipient(result: u32, phase: ir::ObjectPhase, index: u32) -> ir::Recipients {
    ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Result {
        result: ir::ResultId(result),
        phase,
        index,
    }))
}

#[test]
fn returned_card_uses_committed_battlefield_successor() {
    let mut scope = pending();
    let actual = recipient(7, ir::ObjectPhase::After, 0);
    assert!(matches!(
        lower_recipients(&mut Lowering::default(), &mut scope, &actual),
        Ok(Objects::Set(_, 1))
    ));
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::ObjectsInSetInRegion,
            maximum: 1,
            ..
        }
    )));
    assert_eq!(program.captures.len(), 1);
}

#[test]
fn returned_card_refuses_other_receipts_phases_and_indices() {
    for actual in [
        recipient(8, ir::ObjectPhase::After, 0),
        recipient(7, ir::ObjectPhase::Before, 0),
        recipient(7, ir::ObjectPhase::After, 1),
    ] {
        assert!(lower_recipients(&mut Lowering::default(), &mut pending(), &actual).is_err());
    }
    let mut scope = pending();
    scope.bindings.controller_graveyard_targets.clear();
    assert!(
        lower_recipients(
            &mut Lowering::default(),
            &mut scope,
            &recipient(7, ir::ObjectPhase::After, 0)
        )
        .is_err()
    );
}
