//! Public discard, private announcement and payment, then independent resolution.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{CheckedI64, MatchId, PlayerId};
use vizier_magic_wire::state::{
    CastMethod, ModeId, ObjectRole, PhaseKind, RuleTag, VariableId, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
    TargetSelection,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const DISCARD: &str = "ba995901-bb32-45ed-8af8-f98784b5a9b0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

pub(super) struct Cast {
    pub source: &'static str,
    pub spell: &'static str,
    pub land: &'static str,
    pub mana: usize,
    pub x: Option<i64>,
    pub larger_bear: bool,
    pub shares: &'static [i64],
}

fn setup(case: &Cast) -> MagicEngine {
    let pack = wire_pack(case.source);
    let card = |oracle: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: u32::from(oracle == BEAR && case.larger_bear),
        attached_to: None,
    };
    let mut cards = vec![
        card(case.spell, A, ZoneKind::Hand),
        card(BEAR, B, ZoneKind::Battlefield),
    ];
    if case.x.is_some() {
        cards.push(card(DISCARD, A, ZoneKind::Hand));
        cards.push(card(SWAMP, A, ZoneKind::Battlefield));
    }
    cards.extend((0..case.mana).map(|_| card(case.land, A, ZoneKind::Battlefield)));
    for player in [A, B] {
        cards.extend((0..3).map(|_| card(case.land, player, ZoneKind::Library)));
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([87; 16]),
        [87; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..10 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("expected first main phase")
}

fn actor(game: &MagicEngine) -> MagicEngine {
    // The other recipient receives the wait but no private decision.
    assert!(matches!(
        root(game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    root(game, A).expect("acting recipient")
}

fn pay(game: &MagicEngine) -> MagicEngine {
    let mut payer = actor(game);
    let payment = payer.pending_payment().expect("restored payment");
    assert_eq!(payment.player, A);
    assert_eq!(
        payment.sources.len(),
        game.pending_payment().unwrap().sources.len()
    );
    let id = payer.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(&mut payer, &payment, id),
        MagicOutcome::Committed(_)
    ));
    payer
}

fn discarded(game: &mut MagicEngine, case: &Cast, x: i64) -> MagicEngine {
    let object = object_in(game, Some(A), ZoneKind::Hand, DISCARD);
    let start = issued(game, &mut 100, A, &MagicCommand::CastSpell { object });
    assert!(
        matches!(start, MagicOutcome::SuspendedPayment(_)),
        "{start:?}"
    );
    let mut paid = pay(game);
    resolve(&mut paid, &mut 200);
    for viewer in [A, B] {
        let mut copy = root(&paid, viewer).expect("public madness trigger");
        object_in(&copy, None, ZoneKind::Exile, case.spell);
        let mut id = 300;
        assert!(matches!(
            pass(&mut copy, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut copy, &mut id),
            MagicOutcome::SuspendedObjectChoice(_)
        ));
        let mut decline = actor(&copy);
        let offer = decline.pending_object_choice_decision().unwrap();
        let mut id = decline.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut decline, &mut id, A, &offer.cancel()),
            MagicOutcome::Committed(_)
        ));
        for seat in [A, B] {
            let after = root(&decline, seat).expect("after decline");
            object_in(&after, Some(A), ZoneKind::Graveyard, case.spell);
        }
    }
    let mut id = 400;
    assert!(matches!(
        pass(&mut paid, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut paid, &mut id),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    let mut casting = actor(&paid);
    let offer = casting.pending_object_choice_decision().unwrap();
    let card = object_in(&casting, None, ZoneKind::Exile, case.spell);
    assert_eq!(offer.candidates, [card]);
    let mut id = casting.pending_command_id().unwrap().0;
    let accept = offer.choose(card).unwrap();
    let outcome = issued(&mut casting, &mut id, A, &accept);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "{outcome:?}"
    );
    let mut announcing = actor(&casting);
    let pending = announcing.pending_variable_decision().unwrap();
    assert_eq!(pending.player, A);
    assert_eq!(pending.variables[0].maximum.get(), x);
    assert!(pending.choose_x(CheckedI64::new(x + 1)).is_none());
    let command = pending.choose_x(CheckedI64::new(x)).unwrap();
    let mut id = announcing.pending_command_id().unwrap().0;
    let outcome = issued(&mut announcing, &mut id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
    announcing
}

fn cast(case: &Cast) -> MagicEngine {
    let initial = setup(case);
    root(&initial, B).expect("hidden hand");
    let mut game = root(&initial, A).expect("initial cast");
    let pending = if let Some(x) = case.x {
        discarded(&mut game, case, x)
    } else {
        let object = object_in(&game, Some(A), ZoneKind::Hand, case.spell);
        let start = issued(&mut game, &mut 100, A, &MagicCommand::CastSpell { object });
        assert!(matches!(start, MagicOutcome::Suspended(_)), "{start:?}");
        game
    };
    let mut choosing = actor(&pending);
    let target = choosing.pending_target_decision().unwrap();
    let bear = object_in(&choosing, None, ZoneKind::Battlefield, BEAR);
    let mut targets = vec![Target::Object(bear)];
    if !case.shares.is_empty() {
        targets.push(Target::Player(B));
    }
    let command = MagicCommand::ChooseTargets {
        decision_id: target.id,
        decision_revision: target.expected_revision,
        groups: vec![TargetSelection {
            group_id: target.groups[0].id,
            targets,
            divisions: case.shares.to_vec(),
        }],
    };
    let mut id = choosing.pending_command_id().unwrap().0;
    let outcome = issued(&mut choosing, &mut id, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    pay(&choosing)
}

fn check_stack(game: &MagicEngine, case: &Cast) {
    let object = object_in(game, None, ZoneKind::Stack, case.spell);
    let context = game.state().active_flow_context().unwrap();
    let row = context.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Spell(spell) = &row.role else {
        panic!("spell on stack")
    };
    assert_eq!(spell.controller, A);
    let mode = if case.x.is_some() { 2 } else { 1 };
    assert_eq!(spell.choices.modes, [ModeId(mode)]);
    let method = if case.x.is_some() {
        CastMethod::Alternative(RuleTag(70_235))
    } else {
        CastMethod::Normal
    };
    assert_eq!(spell.cast_via, method);
    if case.x.is_some() {
        assert_eq!(
            spell.cast_from,
            context.location(ZoneKind::Exile, None).unwrap()
        );
    }
    assert_eq!(spell.choices.variables.len(), usize::from(case.x.is_some()));
    assert_eq!(
        spell.choices.variables.get(&VariableId(0)).map(|x| x.get()),
        case.x
    );
    assert_eq!(spell.cost.chosen_variables, spell.choices.variables);
    assert!(!spell.payment.payments.is_empty());
    assert!(
        spell
            .choices
            .divisions
            .iter()
            .map(|d| d.amount.get())
            .eq(case.shares.iter().copied())
    );
}

pub(super) fn exercise(case: &Cast, check: impl Fn(&MagicEngine)) {
    let game = cast(case);
    check_stack(&game, case);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("announced spell");
        check_stack(&copy, case);
        assert!(
            root_with_graph(&game, viewer, |graph| {
                let entry = &mut graph.stack[0];
                let row = entry.spell.as_mut().unwrap();
                let choices = row.references.choices.as_mut().unwrap();
                choices.modes = vec![ModeId(if case.x.is_some() { 1 } else { 2 })];
                entry.references.choices.clone_from(&row.references.choices);
            })
            .is_err()
        );
        if case.x.is_some() {
            assert!(
                root_with_graph(&game, viewer, |graph| {
                    let entry = &mut graph.stack[0];
                    let row = entry.spell.as_mut().unwrap();
                    let choices = row.references.choices.as_mut().unwrap();
                    choices.variables.clear();
                    entry.references.choices.clone_from(&row.references.choices);
                })
                .is_err()
            );
        }
        let mut id = 600;
        resolve(&mut copy, &mut id);
        check(&copy);
        for seat in [A, B] {
            let after = root(&copy, seat).expect("resolved spell");
            object_in(&after, Some(A), ZoneKind::Graveyard, case.spell);
            check(&after);
        }
    }
}
