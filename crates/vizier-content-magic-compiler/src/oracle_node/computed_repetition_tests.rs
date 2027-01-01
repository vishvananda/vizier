use super::{ActionKind, Lowering, Scope, counted_decision, ir};
use crate::oracle_node::bindings::Resolution;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, PROLIFERATE_TOTAL_CAPTURE, ProgramKind, choice_prefix};

fn count() -> ir::Expr {
    ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::Any,
    }))
}

#[test]
fn staged_proliferation_keeps_the_operand_and_effective_total() {
    let actor = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    for number in [
        count(),
        ir::Expr::Subtract(Box::new(ir::Expr::Constant(3)), Box::new(count())),
    ] {
        let mut scope = Scope {
            resolution: Resolution::Activated,
            ..Scope::default()
        };
        assert!(
            counted_decision(
                &mut Lowering::default(),
                &mut scope,
                &actor,
                ActionKind::Proliferate,
                Some(&number),
            )
            .is_ok()
        );
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(choice_prefix::staged_sequence(&program));
        let positions = choice_prefix::waiting_positions(&program).unwrap();
        let [position] = positions.as_slice() else {
            panic!("one decision instruction")
        };
        let operand = choice_prefix::proliferation_count(&program, position).unwrap();
        let staged = choice_prefix::staged_choice(&program, position).unwrap();
        assert!(staged.kept.contains(&operand));
        assert!(staged.kept_captures.contains(&PROLIFERATE_TOTAL_CAPTURE));
    }
}

#[test]
fn unrelated_decisions_and_excessive_shortfalls_stay_refused() {
    let actor = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let excessive = ir::Expr::Subtract(
        Box::new(ir::Expr::Constant(i64::from(MAXIMUM_BOUNDED_ITEMS) + 1)),
        Box::new(count()),
    );
    for (action, number) in [
        (ActionKind::Populate, count()),
        (ActionKind::Proliferate, excessive),
    ] {
        assert!(
            counted_decision(
                &mut Lowering::default(),
                &mut Scope::default(),
                &actor,
                action,
                Some(&number),
            )
            .is_err()
        );
    }
}
