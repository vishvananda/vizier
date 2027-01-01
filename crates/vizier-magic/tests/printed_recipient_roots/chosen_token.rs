//! Printed artifacts with linked color and type choices (rules 607.2d and 111.3).
use super::common::{advance_quietly, issued, issued_payment, pass, wire_pack};
use super::knight::{object_in, root, root_with_graph};
use vizier_content_magic::{CounterKind, ManaColor};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target, ViewerProjection, counter_kind_id,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
pub(super) const DESTROY: &str = "bdb3ca68-ec1f-4e16-81cc-d23f8f52c728";

#[derive(Clone, Copy)]
pub(super) struct Artifact {
    pub source: &'static str,
    pub oracle: &'static str,
    pub ordinal: u32,
    pub x: Option<i64>,
}

impl Artifact {
    pub fn game(self, extras: &[(&str, PlayerId, ZoneKind)]) -> (MagicEngine, u64) {
        let pack = wire_pack(self.source);
        let mut rows = vec![(self.oracle, A, ZoneKind::Hand)];
        rows.extend_from_slice(extras);
        for player in [A, B] {
            rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
        }
        rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 12));
        let cards = rows
            .into_iter()
            .map(|(oracle, owner, zone)| PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let mut game = MagicEngine::new_puzzle(
            MatchId([82; 16]),
            [82; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut id = 1;
        main_phase(&mut game, &mut id, A);
        (game, id)
    }

    pub fn object(self, game: &MagicEngine) -> ObjectId {
        object_in(game, None, ZoneKind::Battlefield, self.oracle)
    }

    pub fn cast(self, game: &mut MagicEngine, id: &mut u64, color: u32, kind: &str) {
        let object = object_in(game, Some(A), ZoneKind::Hand, self.oracle);
        let mut outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
        if let Some(x) = self.x {
            let MagicOutcome::SuspendedVariables(choice) = outcome else {
                panic!("expected X: {outcome:?}");
            };
            assert!(choice.choose_x(CheckedI64::new(-1)).is_none());
            assert!(choice.choose_x(CheckedI64::new(50)).is_none());
            private_wait(game, B);
            let mut copy = root(game, A).expect("private X root");
            let chosen = copy
                .pending_variable_decision()
                .unwrap()
                .choose_x(CheckedI64::new(x))
                .unwrap();
            let mut next = copy.pending_command_id().unwrap().0;
            let result = issued(&mut copy, &mut next, A, &chosen);
            pay(&mut copy, &mut next, result, A);
            let chosen = choice.choose_x(CheckedI64::new(x)).unwrap();
            outcome = issued(game, id, A, &chosen);
        }
        pay(game, id, outcome, A);
        for viewer in [A, B] {
            let mut copy = root(game, viewer).expect("cast root");
            let mut next = 2;
            enter(&mut copy, &mut next, color, kind);
            self.assert_choices(&copy, color, kind);
        }
        enter(game, id, color, kind);
        self.assert_choices(game, color, kind);
    }

    fn assert_choices(self, game: &MagicEngine, color: u32, kind: &str) {
        use vizier_magic_wire::state::{
            CHOSEN_COLOR_DESIGNATION, CHOSEN_CREATURE_TYPE_DESIGNATION, Color, TypedValue,
        };
        let context = game.state().active_flow_context().unwrap();
        let id = self.object(game);
        let (_, object) = context.objects().find(|(object, _)| *object == id).unwrap();
        let subtype = game
            .card_pack()
            .catalog()
            .registries
            .subtypes
            .id_for(kind)
            .unwrap();
        assert!(object.designations.iter().any(|record| {
            record.kind == CHOSEN_COLOR_DESIGNATION
                && record.slot == 0
                && record.value == TypedValue::Color(Color::ALL[(color - 1) as usize])
        }));
        assert!(object.designations.iter().any(|record| {
            record.kind == CHOSEN_CREATURE_TYPE_DESIGNATION
                && record.slot == 0
                && record.value == TypedValue::CreatureType(subtype)
        }));
        let count = object
            .counters
            .get(&counter_kind_id(CounterKind::Charge))
            .map_or(0, |count| count.get());
        assert_eq!(count, self.x.unwrap_or(0));
    }

    pub fn activate(self, game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
        let activation = AbilityActivation {
            source: self.object(game),
            ability_ordinal: self.ordinal,
        };
        let result = issued(
            game,
            id,
            player,
            &MagicCommand::ActivateAbility { activation },
        );
        pay(game, id, result, player);
    }
}

fn private_wait(game: &MagicEngine, observer: PlayerId) {
    let result = root_with_graph(game, observer, |graph| {
        assert!(graph.is_private_wait_for(observer));
        assert!(graph.pending_entry_values.is_none());
        assert!(graph.pending_variables.is_none());
        assert!(graph.pending_payment.is_none());
    });
    assert!(matches!(result, Err(SimulationError::IncompleteKnowledge)));
}

fn pay(game: &mut MagicEngine, id: &mut u64, result: MagicOutcome, player: PlayerId) {
    if let MagicOutcome::SuspendedPayment(payment) = result {
        assert_eq!(payment.player, player);
        private_wait(game, if player == A { B } else { A });
        let mut copy = root(game, player).expect("recipient payment");
        let choice = copy.pending_payment().unwrap();
        let pending = copy.pending_command_id().unwrap();
        issued_payment(&mut copy, &choice, pending);
        let pending = game.pending_command_id().unwrap();
        issued_payment(game, &payment, pending);
        *id = pending.0 + 1;
    } else {
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
}

pub(super) fn main_phase(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..96 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        assert!(matches!(
            advance_quietly(game, id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("main phase");
}

fn mode(game: &MagicEngine, value: ModeId) -> MagicCommand {
    let pending = game.pending_mode_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (A, A));
    assert!(pending.choose_none().is_none());
    assert!(pending.choose_modes(vec![value, value]).is_none());
    assert!(pending.choose_modes(vec![ModeId(u32::MAX)]).is_none());
    let answer = pending.choose_modes(vec![value]).unwrap();
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &answer
        )
        .is_err()
    );
    answer
}

fn finish_type(game: &mut MagicEngine, kind: &str) -> u64 {
    let subtype = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for(kind)
        .unwrap();
    let answer = mode(game, ModeId(subtype.index() + 1));
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &answer),
        MagicOutcome::Committed(_)
    ));
    id
}

fn enter(game: &mut MagicEngine, id: &mut u64, color: u32, kind: &str) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    assert!(matches!(pass(game, id), MagicOutcome::SuspendedModes(_)));
    for viewer in [A, B] {
        let mut copy = root(game, viewer).expect("first public entry choice");
        let answer = mode(&copy, ModeId(color));
        let mut next = copy.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut copy, &mut next, A, &answer),
            MagicOutcome::SuspendedModes(_)
        ));
        finish_type(&mut copy, kind);
    }
    let answer = mode(game, ModeId(color));
    let old = game.pending_mode_decision().unwrap();
    assert_eq!(old.modes.len(), 5);
    assert!(matches!(
        issued(game, id, A, &answer),
        MagicOutcome::SuspendedModes(_)
    ));
    let now = game.pending_mode_decision().unwrap();
    assert_ne!(
        (now.id, now.expected_revision),
        (old.id, old.expected_revision)
    );
    private_wait(game, B);
    let mut copy = root(game, A).expect("retained color");
    finish_type(&mut copy, kind);
    *id = finish_type(game, kind);
}

pub(super) fn tokens(game: &MagicEngine) -> Vec<(PlayerId, String, u8, i64, i64)> {
    let catalog = game.card_pack().catalog();
    let context = game.state().active_flow_context().unwrap();
    let mut tokens = Vec::new();
    for (id, object) in context.objects().filter(|(_, object)| object.is_token()) {
        let values = game.current_characteristics(id).unwrap();
        let [kind] = values.type_line.subtypes.as_slice() else {
            panic!("one creature type")
        };
        let subtype = catalog
            .registries
            .subtypes
            .get(*kind)
            .unwrap()
            .external_id
            .clone();
        let name = &catalog
            .registries
            .card_names
            .get(values.name)
            .unwrap()
            .external_id;
        assert_eq!(name, &format!("{subtype} Token"));
        assert_eq!(
            values.type_line.card_types.as_slice(),
            [catalog.registries.card_types.id_for("Creature").unwrap()]
        );
        let player = values.controller.unwrap();
        assert_eq!(game.object_owner(object.id), Some(player));
        tokens.push((
            player,
            subtype,
            values.colors.bits(),
            values.power.unwrap().get(),
            values.toughness.unwrap().get(),
        ));
    }
    tokens.sort();
    tokens
}

pub(super) fn resolve_tokens(
    game: &mut MagicEngine,
    id: &mut u64,
    expected: &[(PlayerId, &str, ManaColor, i64)],
) {
    let mut wanted = expected
        .iter()
        .map(|(player, name, color, size)| {
            (
                *player,
                (*name).to_owned(),
                color.runtime_bit(),
                *size,
                *size,
            )
        })
        .collect::<Vec<_>>();
    wanted.sort();
    for viewer in [A, B] {
        let mut copy = root(game, viewer).expect("stack root");
        let mut next = 2;
        super::knight::resolve(&mut copy, &mut next);
        assert_eq!(tokens(&copy), wanted);
    }
    super::knight::resolve(game, id);
    assert_eq!(tokens(game), wanted);
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("token root");
        assert_eq!(tokens(&copy), wanted);
    }
}

pub(super) fn charge(game: &mut MagicEngine, id: &mut u64, target: ObjectId, core: &str) {
    let source = object_in(game, None, ZoneKind::Battlefield, core);
    let activation = AbilityActivation {
        source,
        ability_ordinal: 0,
    };
    let MagicOutcome::Suspended(choice) =
        issued(game, id, A, &MagicCommand::ActivateAbility { activation })
    else {
        panic!("charge counter target")
    };
    let answer = choice.choose_single(Target::Object(target)).unwrap();
    let result = issued(game, id, A, &answer);
    pay(game, id, result, A);
    super::knight::resolve(game, id);
}
