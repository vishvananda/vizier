use super::*;
use vizier_rules::ActionKind;

fn replace_draw(program: &mut vizier_rules::Program) {
    let index = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::DrawRevealDiscardUnlessCardTypes,
                    ..
                }
            )
        })
        .unwrap();
    let count = Register::new(10, ValueType::Int);
    let put = Register::new(11, ValueType::Int);
    let kind = ActionKind::LibraryTopChoiceAfterDraw;
    program.operations.splice(
        index..=index,
        [
            Operation::ConstInt {
                out: count,
                value: 2,
            },
            Operation::ConstInt { out: put, value: 1 },
            Operation::ApplyAction {
                kind,
                inputs: vec![program.parameters[0], count, put],
                continuation_slot: Some(0),
                item_bound: 2,
            },
        ],
    );
    program
        .required_capabilities
        .insert(Capability::CoreAction(kind));
    program
        .required_capabilities
        .remove(&Capability::CoreAction(
            ActionKind::DrawRevealDiscardUnlessCardTypes,
        ));
    program
        .required_capabilities
        .extend(kind.contract().required_capabilities);
}

fn replacement_chain(mode: vizier_magic::ExecutionMode, outside: bool) -> MagicEngine {
    let (mut engine, pack, next) =
        draw_replacements::setup_with_program(mode, outside, replace_draw);
    let selection = engine.pending_object_group_decision().unwrap();
    assert_eq!(
        selection.kind,
        crate::ObjectGroupChoiceKind::LibrarySelection
    );
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        21
    );
    let mut outcome = draw_replacements::restored_answer(
        &mut engine,
        &pack,
        next,
        selection.choose(vec![selection.candidates[0]]).unwrap(),
    );
    if outside {
        let MagicOutcome::SuspendedComponent(component) = outcome else {
            panic!("outside replacement: {outcome:?}");
        };
        assert!(engine.project(PlayerId(2)).component.is_none());
        outcome = draw_replacements::restored_answer(
            &mut engine,
            &pack,
            next,
            component.choose(component.candidates[0]).unwrap(),
        );
    }
    let MagicOutcome::SuspendedObjectGroup(library) = outcome else {
        panic!("library return: {outcome:?}");
    };
    assert!(library.ordered);
    assert_eq!((library.minimum, library.maximum), (1, 1));
    assert_eq!(library.candidates.len(), 2);
    assert!(engine.project(PlayerId(2)).object_group.is_none());
    assert_eq!(
        engine.project(PlayerId(1)).object_group.unwrap().prompt,
        "Put cards on top of your library, top to bottom"
    );
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        21
    );
    let outcome = draw_replacements::restored_answer(
        &mut engine,
        &pack,
        next,
        library.choose(vec![library.candidates[1]]).unwrap(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        24
    );
    engine
}

#[test]
fn library_return_restores_after_draw_selection_and_outside_replacement() {
    for outside in [false, true] {
        let checked = replacement_chain(vizier_magic::ExecutionMode::Checked, outside);
        let production = replacement_chain(vizier_magic::ExecutionMode::Production, outside);
        assert_eq!(checked.state(), production.state());
        assert_eq!(checked.batches(), production.batches());
    }
}
