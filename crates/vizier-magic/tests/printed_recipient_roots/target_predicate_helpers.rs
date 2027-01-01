//! Exercise printed targeting from the caster's decision and both public roots.
use crate::common::{issued, issued_payment, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticObjectReference,
    SemanticReferenceTarget, SimulationError, Target,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
pub(super) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

pub(super) fn puzzle(source: &str, rows: &[(&str, PlayerId, ZoneKind)]) -> MagicEngine {
    let pack = wire_pack(source);
    let cards = rows
        .iter()
        .copied()
        .chain([(ISLAND, A, ZoneKind::Library), (BEAR, B, ZoneKind::Library)])
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn observer_wait(game: &MagicEngine, viewer: PlayerId) {
    match root(game, viewer) {
        Ok(observer) => assert!(observer.open_decision().is_none()),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer wait: {error:?}"),
    }
}

pub(super) fn pay(game: &mut MagicEngine, id: &mut u64, outcome: &MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        observer_wait(game, if payment.player == A { B } else { A });
        let mut payer = root(game, payment.player).unwrap();
        let prompt = payer.pending_payment().unwrap();
        let command = payer.pending_command_id().unwrap();
        let settled = issued_payment(&mut payer, &prompt, command);
        assert!(matches!(&settled, MagicOutcome::Committed(_)));
        *id = game.pending_command_id().unwrap().0;
        let result = issued_payment(game, payment, ClientCommandId(*id));
        assert!(matches!(&result, MagicOutcome::Committed(_)), "{result:?}");
        *id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn answer(game: &mut MagicEngine, zone: ZoneKind, oracle: &str) -> u64 {
    let expected = Target::Object(object_in(game, None, zone, oracle));
    let decision = game.pending_target_decision().unwrap();
    assert_eq!(decision.authority, A);
    assert_eq!(decision.groups.len(), 1);
    assert_eq!(decision.groups[0].legal_targets, [expected]);
    let command = decision.choose_single(expected).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    pay(game, &mut id, &outcome);
    id
}

pub(super) fn exercise(
    game: &mut MagicEngine,
    id: &mut u64,
    spell: &str,
    mode: Option<usize>,
    target: (ZoneKind, &str),
    verify: impl Fn(&MagicEngine),
) {
    for viewer in [A, B] {
        root(game, viewer).unwrap();
    }
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    let mut outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let Some(index) = mode {
        let MagicOutcome::SuspendedModes(choice) = &outcome else {
            panic!("expected two modes, got {outcome:?}");
        };
        assert_eq!(choice.modes.len(), 2);
        observer_wait(game, B);
        let mut modal = root(game, A).unwrap();
        let prompt = modal.pending_mode_decision().unwrap();
        assert_eq!(prompt.modes, choice.modes);
        let option = prompt.choose_one(prompt.modes[index]).unwrap();
        let mut cursor = modal.pending_command_id().unwrap().0;
        let selected = issued(&mut modal, &mut cursor, A, &option);
        assert!(matches!(&selected, MagicOutcome::Suspended(_)));
        let command = choice.choose_one(choice.modes[index]).unwrap();
        *id = game.pending_command_id().unwrap().0;
        outcome = issued(game, id, A, &command);
    }
    assert!(
        matches!(&outcome, MagicOutcome::Suspended(_)),
        "{outcome:?}"
    );

    let mut actor = root(game, A).unwrap();
    observer_wait(game, B);
    // Replace the true candidate with a real, visible land. The handle
    // resolves, so refusal must also check what the target admits.
    let forged = root_with_graph(game, A, |graph| {
        let land = graph
            .battlefield
            .iter()
            .find(|row| row.characteristics.power.is_none())
            .unwrap();
        graph.pending_targets.as_mut().unwrap().groups[0].legal_targets[0] =
            SemanticReferenceTarget::Object(SemanticObjectReference::Present(land.handle));
    });
    assert!(matches!(&forged, Err(SimulationError::InvalidObservation)));

    let mut next = answer(&mut actor, target.0, target.1);
    resolve(&mut actor, &mut next);
    verify(&actor);

    *id = answer(game, target.0, target.1);
    for viewer in [A, B] {
        let mut stack = root(game, viewer).unwrap();
        let mut command = 900;
        resolve(&mut stack, &mut command);
        verify(&stack);
    }
    resolve(game, id);
    verify(game);
    for viewer in [A, B] {
        verify(&root(game, viewer).unwrap());
    }
}
