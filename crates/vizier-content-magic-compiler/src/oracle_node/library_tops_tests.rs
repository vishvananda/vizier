//! One current top card per player, without exposing other player-set forms.
use super::{
    bindings::Scope,
    context::Lowering,
    objects::{self, Objects},
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, SelectorKind};

#[test]
fn all_players_library_tops_use_the_existing_bounded_selector() {
    let set = ir::ObjectSet::LibraryTops(ir::PlayerSet::All);
    let mut scope = Scope::default();
    assert!(matches!(
        objects::lower_objects(&mut Lowering::default(), &mut scope, &set),
        Ok(Objects::Set(_, MAXIMUM_BOUNDED_ITEMS))
    ));
    let program = scope.emitter.finish(ProgramKind::Resolution);
    let [
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            ..
        },
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::Select {
            selector: SelectorKind::TopLibraryCardsOfPlayers,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("unexpected top selector: {:?}", program.operations)
    };
    assert_eq!(inputs, &[*players, *count]);
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn opponents_library_tops_are_the_tops_that_an_opponent_owns() {
    let set =
        ir::ObjectSet::LibraryTops(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController));
    let mut scope = Scope::default();
    assert!(matches!(
        objects::lower_objects(&mut Lowering::default(), &mut scope, &set),
        Ok(Objects::Set(_, MAXIMUM_BOUNDED_ITEMS))
    ));
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::SelectMatching {
            predicate: vizier_rules::ObjectPredicate::OwnedByOpponentOf(0),
            ..
        }
    )));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn unsupported_player_sets_remain_refused() {
    let players = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let set = ir::ObjectSet::LibraryTops(players);
    let mut lowering = Lowering::default();
    assert!(objects::lower_objects(&mut lowering, &mut Scope::default(), &set).is_err());
    assert_eq!(lowering.into_refusals()[0].form, "ObjectSet::LibraryTops");
}
