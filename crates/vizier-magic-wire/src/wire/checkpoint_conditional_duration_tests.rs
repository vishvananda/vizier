use super::*;
use crate::state::{
    Duration, GameFlowState, ObjectReference, ObjectRole, PriorityState, RulesSource, TypedValue,
};

const PACKET: &str = r#"{"collector_number": "242", "keywords": [], "mana_cost": "{2}{G}", "oracle_text": "{2}{G}, {T}: Untap target creature.", "power": "1", "set": "ICE", "toughness": "1", "type_line": "Creature \u2014 Ouphe", "oracle_id": "6d1f8073-4da2-4abc-abb4-2053c4a40bbf", "name": "Fyndhorn Brownie", "layout": "normal"}
{"collector_number": "131", "keywords": [], "mana_cost": "{3}{B}", "oracle_text": "{B}: This creature gets +1/+1 until end of turn.", "power": "1", "set": "ICE", "toughness": "2", "type_line": "Creature \u2014 Shade", "oracle_id": "23c74c42-11bd-4fba-b1cb-93b96f5a11fb", "name": "Hoar Shade", "layout": "normal"}
{"collector_number": "152", "keywords": [], "mana_cost": "{2}{B}", "oracle_text": "You may choose not to untap this creature during your untap step.\n{T}: Tap target land. It doesn't untap during its controller's untap step for as long as this creature remains tapped.", "power": "1", "set": "ICE", "toughness": "1", "type_line": "Creature \u2014 Worm", "oracle_id": "b86ccfc1-a26b-4942-9d77-fef7676c77be", "name": "Mole Worms", "layout": "normal"}
{"collector_number": "263", "keywords": [], "mana_cost": "{4}{G}{G}", "oracle_text": "{R}{G}: This creature gets +1/-1 until end of turn.", "power": "5", "set": "ICE", "toughness": "5", "type_line": "Creature \u2014 Yeti", "oracle_id": "fd65468c-d75a-4be2-8a0c-9c4e808e3dd0", "name": "Shambling Strider", "layout": "normal"}
{"oracle_id": "00000000-0000-4000-8000-000000007201", "name": "Mana Fixture", "layout": "normal", "type_line": "Artifact", "oracle_text": "{T}: Add {B}{B}{B}{B}.\n{T}: Add {R}{R}{R}{R}.\n{T}: Add {G}{G}{G}{G}.\n{0}: Untap this artifact.", "mana_cost": "{0}"}
{"oracle_id": "00000000-0000-4000-8000-000000007202", "name": "Interaction Fixture", "layout": "normal", "type_line": "Artifact", "oracle_text": "{0}: Destroy target creature.\n{0}: Exile target creature. Its controller gains life equal to its power.\n{0}: Return target creature to its owner's hand.\n{0}: Tap target artifact, creature, or land.\n{0}: Untap target artifact, creature, or land.", "mana_cost": "{0}"}
{"oracle_id": "00000000-0000-4000-8000-000000007203", "name": "Land Fixture", "layout": "normal", "type_line": "Basic Land — Forest", "oracle_text": "({T}: Add {G}.)", "mana_cost": "", "keywords": [], "produced_mana": ["G"]}
{"oracle_id": "00000000-0000-4000-8000-000000007204", "name": "Copy Fixture", "layout": "normal", "type_line": "Creature", "oracle_text": "You may have this creature enter as a copy of any creature on the battlefield.", "mana_cost": "{0}", "power": "0", "toughness": "0"}"#;

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BROWNIE: &str = "6d1f8073-4da2-4abc-abb4-2053c4a40bbf";
const SHADE: &str = "23c74c42-11bd-4fba-b1cb-93b96f5a11fb";
const WORMS: &str = "b86ccfc1-a26b-4942-9d77-fef7676c77be";
const STRIDER: &str = "fd65468c-d75a-4be2-8a0c-9c4e808e3dd0";
const MANA: &str = "00000000-0000-4000-8000-000000007201";
const SWITCH: &str = "00000000-0000-4000-8000-000000007202";
const LAND: &str = "00000000-0000-4000-8000-000000007203";
const COPY: &str = "00000000-0000-4000-8000-000000007204";

#[derive(Clone)]
struct Fixture {
    engine: MagicEngine,
    twin: Option<MagicEngine>,
    next: u64,
    opponent_land_turn: Option<u64>,
}

impl Fixture {
    /// Turn and priority navigation reads the active flow the projection copies
    /// verbatim, so advancing a turn never pays for a full view. Every asserted
    /// fact still comes from committed outcomes, state and events.
    fn flow(&self) -> &GameFlowState {
        self.engine
            .state()
            .active_flow_context()
            .expect("active flow")
            .flow()
    }

    fn active_player(&self) -> Option<PlayerId> {
        self.flow().turn.player.active()
    }

    fn holder(&self) -> Option<PlayerId> {
        match self.flow().priority {
            PriorityState::Window { holder, .. } => Some(holder),
            PriorityState::Unavailable | PriorityState::TriggerPlacement { .. } => None,
        }
    }

    fn send(&mut self, player: PlayerId, command: MagicCommand) -> MagicOutcome {
        let before = self.engine.state().clone();
        let batch = self.engine.batches().len();
        let meta = player_meta(&self.engine, player, self.next);
        // An answer resumes the command that opened the decision, so a rejected
        // answer keeps its client command id for the answer that replaces it.
        let answers_decision = !matches!(
            command,
            MagicCommand::PassPriority
                | MagicCommand::PlayLand { .. }
                | MagicCommand::CastSpell { .. }
                | MagicCommand::ActivateAbility { .. }
                | MagicCommand::ActivateManaAbility { .. }
                | MagicCommand::DeclareAttackers { .. }
                | MagicCommand::DeclareBlockers { .. }
        );
        let actual = self.engine.submit(meta, command.clone());
        if let Some(twin) = &mut self.twin {
            assert_eq!(twin.submit(meta, command), actual);
            assert_eq!(twin.state(), self.engine.state());
            assert_eq!(twin.batches(), self.engine.batches());
        }
        if matches!(actual, MagicOutcome::Committed(_)) {
            assert_eq!(
                self.engine.batches().last().unwrap().state_hash,
                self.engine.state().canonical_hash()
            );
            assert_eq!(
                MagicEngine::production_replay(before, &self.engine.batches()[batch..]).unwrap(),
                *self.engine.state()
            );
        }
        if matches!(
            actual,
            MagicOutcome::Committed(_) | MagicOutcome::DecisionAborted
        ) || (matches!(actual, MagicOutcome::Rejected(_)) && !answers_decision)
        {
            self.next += 1;
        }
        actual
    }

    fn committed(&mut self, player: PlayerId, command: MagicCommand) {
        let result = self.send(player, command);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }

    fn id(&self, oracle: &str, zone: ZoneKind) -> ObjectId {
        object(
            &self.engine,
            self.engine.card_pack().id_for_oracle(oracle).unwrap(),
            zone,
        )
    }

    fn resolve(&mut self) {
        for _ in 0..2 {
            let holder = self.holder().expect("priority");
            self.committed(holder, MagicCommand::PassPriority);
        }
    }

    fn activate(&mut self, source: ObjectId, ordinal: u32, target: Option<ObjectId>) {
        let result = self.send(
            A,
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: ordinal,
                },
            },
        );
        self.answer(result, target);
    }

    fn answer(&mut self, mut result: MagicOutcome, target: Option<ObjectId>) {
        if let MagicOutcome::Suspended(decision) = result {
            result = self.send(
                A,
                decision
                    .choose_single(Target::Object(target.expect("target")))
                    .expect("legal target"),
            );
        }
        if let MagicOutcome::SuspendedPayment(payment) = result {
            result = self.send(
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: crate::ManaPaymentChoice::auto_pay(),
                },
            );
        }
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }

    /// Fills the pool with four mana of each payable color before a payment, so
    /// no assertion depends on which source an automatic payment would tap.
    fn mana(&mut self) {
        let source = self.id(MANA, ZoneKind::Battlefield);
        for ordinal in 0..3 {
            self.untap_mana_source(source);
            self.committed(
                A,
                MagicCommand::ActivateManaAbility {
                    activation: crate::ManaAbilityActivation {
                        source,
                        ability_ordinal: ordinal,
                        mana_kind: None,
                        sacrifice: None,
                        counters_removed: None,
                    },
                },
            );
        }
        self.untap_mana_source(source);
    }

    fn untap_mana_source(&mut self, source: ObjectId) {
        if self.tapped(source) {
            self.activate(source, 3, None);
            self.resolve();
        }
    }

    fn cast(&mut self, oracle: &str) {
        let source = self.id(oracle, ZoneKind::Hand);
        let result = self.send(A, MagicCommand::CastSpell { object: source });
        self.answer(result, None);
        self.resolve();
    }

    fn switch(&mut self, ordinal: u32, target: ObjectId) {
        self.activate(
            self.id(SWITCH, ZoneKind::Battlefield),
            ordinal,
            Some(target),
        );
        self.resolve();
    }

    fn tapped(&self, id: ObjectId) -> bool {
        let ObjectRole::Permanent(permanent) = &self.engine.state().objects().get(id).unwrap().role
        else {
            panic!("permanent")
        };
        permanent.tapped
    }

    fn checkpoint(&mut self) {
        let bytes = encode_checkpoint_bytes(&self.engine);
        let mut restored =
            decode_checkpoint_bytes(&bytes, self.engine.card_pack().clone()).unwrap();
        assert_eq!(encode_checkpoint_bytes(&restored), bytes);
        assert_eq!(
            restored.serialization_record(),
            self.engine.serialization_record()
        );
        restored.set_execution_mode(vizier_magic::ExecutionMode::Checked);
        self.twin = Some(restored);
    }

    fn replay(&self) {
        let record = self.engine.serialization_record();
        assert_eq!(
            MagicEngine::production_replay(record.initial_state, self.engine.batches()).unwrap(),
            *self.engine.state()
        );
    }

    /// Advances to the next turn without attacking, checkpointing every optional
    /// untap decision and answering it with `keep_tapped`.
    fn next_turn(&mut self, keep_tapped: bool) {
        let active = self.active_player();
        let defender = if active == Some(A) { B } else { A };
        for _ in 0..80 {
            let (turn, phase, step) = {
                let machine = &self.flow().turn;
                (machine.turn.0, machine.phase, machine.step)
            };
            let holder = self.holder();
            if self.active_player() != active {
                return;
            }
            if active == Some(B)
                && phase == PhaseKind::PrecombatMain
                && holder == Some(B)
                && self.opponent_land_turn != Some(turn)
                && let Some(land) = self.hand_land(B)
            {
                self.opponent_land_turn = Some(turn);
                self.committed(B, MagicCommand::PlayLand { object: land });
                continue;
            }
            let result = match (holder, step) {
                (Some(holder), _) => self.send(holder, MagicCommand::PassPriority),
                (None, Some(StepKind::DeclareAttackers)) => self.send(
                    active.expect("active player"),
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: vec![],
                        defender,
                        bands: vec![],
                    },
                ),
                (None, Some(StepKind::DeclareBlockers)) => {
                    self.send(defender, MagicCommand::DeclareBlockers { blocks: vec![] })
                }
                (None, step) => panic!("no progression from {phase:?} {step:?}"),
            };
            self.progress(result, keep_tapped);
        }
        panic!("bounded turn progression");
    }

    /// Answers every optional untap choice the command reaches, checkpointing
    /// each one for restore evidence, until the command commits.
    fn progress(&mut self, mut result: MagicOutcome, keep_tapped: bool) {
        for _ in 0..12 {
            result = match result {
                MagicOutcome::Committed(_) => return,
                MagicOutcome::SuspendedTapState(decision) => {
                    self.checkpoint();
                    self.send(decision.player, decision.choose(keep_tapped))
                }
                other => panic!("turn progression: {other:?}"),
            };
        }
        panic!("bounded boundary decisions");
    }

    /// Finds a land the player can still play, keeping both hands within the
    /// maximum size so no cleanup discard interrupts a turn boundary.
    fn hand_land(&self, player: PlayerId) -> Option<ObjectId> {
        let definition = self.engine.card_pack().id_for_oracle(LAND)?;
        let state = self.engine.state();
        state.objects().iter().find_map(|(id, object)| {
            let region = state.root_instance().regions.get(object.location.region)?;
            (region.scope == crate::state::RegionScope::Player(player)
                && region.kind == ZoneKind::Hand
                && object
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    == Some(definition))
            .then_some(id)
        })
    }

    /// Passes the upkeep and draw boundaries so the active player holds priority
    /// in a main phase, where lands and sorcery-timed actions are legal.
    fn main_phase(&mut self, keep_tapped: bool) {
        for _ in 0..20 {
            let holder = self.holder();
            if self.flow().turn.phase == PhaseKind::PrecombatMain && holder == self.active_player()
            {
                return;
            }
            let holder = holder.expect("priority before combat");
            let result = self.send(holder, MagicCommand::PassPriority);
            self.progress(result, keep_tapped);
        }
        panic!("bounded main-phase progression");
    }
}

fn fixture(copy: bool) -> Fixture {
    let pack = CardPack::from_json_lines(PACKET).unwrap();
    let id = |oracle| pack.id_for_oracle(oracle).unwrap();
    let opening = [
        MANA,
        SWITCH,
        WORMS,
        BROWNIE,
        SHADE,
        if copy { COPY } else { STRIDER },
        LAND,
    ];
    let first = std::iter::repeat_n(id(LAND), 8)
        .chain(opening.iter().rev().map(|o| id(o)))
        .collect();
    let mut f = Fixture {
        engine: MagicEngine::new_with_opening_hands(
            MatchId([6; 16]),
            [73; 32],
            pack.clone(),
            [(A, first), (B, vec![id(LAND); 15])],
            7,
        )
        .unwrap(),
        twin: None,
        next: 1,
        opponent_land_turn: None,
    };
    f.engine
        .set_execution_mode(vizier_magic::ExecutionMode::Production);
    f.cast(MANA);
    f.mana();
    f.cast(SWITCH);
    for oracle in [WORMS, BROWNIE, SHADE] {
        f.cast(oracle);
    }
    for oracle in [WORMS, BROWNIE] {
        reject_activation(&mut f, oracle, u32::from(oracle == WORMS));
    }
    if !copy {
        f.mana();
        f.cast(STRIDER);
    }
    let land = f.id(LAND, ZoneKind::Hand);
    f.committed(A, MagicCommand::PlayLand { object: land });
    // The opponent plays its own land during its turn, giving the tests a land
    // that stays outside every asserted effect.
    f.next_turn(false);
    f.next_turn(false);
    f.main_phase(false);
    f.replay();
    f
}

fn lands(f: &Fixture) -> Vec<ObjectId> {
    let definition = f.engine.card_pack().id_for_oracle(LAND).unwrap();
    f.engine
        .state()
        .objects()
        .iter()
        .filter_map(|(id, obj)| {
            let region = f
                .engine
                .state()
                .root_instance()
                .regions
                .get(obj.location.region)?;
            (region.kind == ZoneKind::Battlefield
                && obj
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    == Some(definition))
            .then_some(id)
        })
        .collect()
}

fn creations(f: &Fixture, start: usize) -> Vec<&crate::state::EffectState> {
    f.engine.batches()[start..]
        .iter()
        .flat_map(|b| &b.events)
        .filter_map(|e| match &e.kind {
            MagicEventKind::EffectCreated(effect) => Some(effect.as_ref()),
            _ => None,
        })
        .collect()
}

fn restrict(f: &mut Fixture, source: ObjectId, target: ObjectId) {
    f.activate(source, 1, Some(target));
    assert!(f.tapped(source));
}

#[test]
fn source_departure_before_resolution() {
    for removal in [0, 1] {
        let mut f = fixture(false);
        let source = f.id(WORMS, ZoneKind::Battlefield);
        let targets = lands(&f);
        f.checkpoint();
        restrict(&mut f, source, targets[0]);
        f.switch(removal, source);
        assert!(f.engine.state().objects().get(source).is_none());
        f.checkpoint();
        let expected = f.engine.state().effects().next_ids(1).unwrap()[0];
        let start = f.engine.batches().len();
        f.resolve();
        assert!(f.tapped(targets[0]));
        assert!(!f.tapped(targets[1]));
        assert!(creations(&f, start).is_empty());
        assert_eq!(f.engine.state().effects().next_ids(1).unwrap()[0], expected);
        f.mana();
        f.activate(f.id(SHADE, ZoneKind::Battlefield), 0, None);
        f.resolve();
        assert_eq!(creations(&f, start)[0].id, expected);
        f.replay();
    }
}

#[test]
fn tapped_interval_continuity() {
    for untap_before in [false, true] {
        let mut f = fixture(false);
        let source = f.id(WORMS, ZoneKind::Battlefield);
        let targets = lands(&f);
        restrict(&mut f, source, targets[0]);
        if untap_before {
            f.switch(4, source);
        }
        let start = f.engine.batches().len();
        f.resolve();
        assert_eq!(creations(&f, start).len(), usize::from(!untap_before));
        assert!(f.tapped(targets[0]));
        assert!(!f.tapped(targets[1]));
        if !untap_before {
            let effect = creations(&f, start)[0];
            assert_eq!(
                effect.source,
                RulesSource::Object(ObjectReference::Live(source))
            );
            assert_eq!(
                effect.captured,
                vec![TypedValue::Object(ObjectReference::Live(targets[0]))]
            );
            assert!(matches!(
                effect.duration,
                Duration::WhileSourceRemainsTapped { .. }
            ));
            f.checkpoint();
            f.switch(4, targets[0]);
            assert!(
                !f.tapped(targets[0]),
                "explicit untap bypasses step restriction"
            );
            f.switch(3, targets[0]);
            f.switch(4, source);
        }
        f.switch(3, source);
        f.next_turn(true);
        f.next_turn(true);
        assert!(
            !f.tapped(targets[0]),
            "retapping never revives an ended interval"
        );
        f.checkpoint();
        f.replay();
    }
}

#[test]
fn copied_source_identity_and_departure() {
    for lose_copy in [false, true] {
        let mut f = fixture(true);
        let original = f.id(WORMS, ZoneKind::Battlefield);
        let spell = f.id(COPY, ZoneKind::Hand);
        f.committed(A, MagicCommand::CastSpell { object: spell });
        let holder = f.holder().expect("priority");
        f.committed(holder, MagicCommand::PassPriority);
        let holder = f.holder().expect("priority");
        let MagicOutcome::SuspendedObjectChoice(choice) =
            f.send(holder, MagicCommand::PassPriority)
        else {
            panic!("copy choice")
        };
        f.committed(A, choice.choose(original).unwrap());
        let copy = f.id(COPY, ZoneKind::Battlefield);
        assert_ne!(copy, original);
        f.next_turn(false);
        f.next_turn(false);
        let target = lands(&f)[0];
        restrict(&mut f, copy, target);
        f.switch(0, if lose_copy { copy } else { original });
        let start = f.engine.batches().len();
        f.resolve();
        assert!(f.tapped(target));
        assert_eq!(creations(&f, start).len(), usize::from(!lose_copy));
        if !lose_copy {
            assert_eq!(
                creations(&f, start)[0].source,
                RulesSource::Object(ObjectReference::Live(copy))
            );
        }
        f.replay();
    }
}

/// A tap cost the source cannot pay, whether it is already tapped or has not
/// been controlled since the turn began, rejects the activation outright.
fn reject_activation(f: &mut Fixture, oracle: &str, ordinal: u32) {
    let before = f.engine.state().clone();
    let result = f.send(
        A,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: f.id(oracle, ZoneKind::Battlefield),
                ability_ordinal: ordinal,
            },
        },
    );
    assert!(matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
    assert_eq!(f.engine.state(), &before);
}

/// An ineligible target is neither offered nor accepted, and the abandoned
/// activation leaves no cost paid.
fn reject_target(f: &mut Fixture, oracle: &str, ordinal: u32, invalid: ObjectId) {
    let before = f.engine.state().clone();
    let result = f.send(
        A,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: f.id(oracle, ZoneKind::Battlefield),
                ability_ordinal: ordinal,
            },
        },
    );
    let MagicOutcome::Suspended(decision) = result else {
        panic!("target decision: {result:?}")
    };
    assert!(decision.choose_single(Target::Object(invalid)).is_none());
    let result = f.send(
        A,
        MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups: vec![crate::TargetSelection {
                group_id: decision.groups[0].id,
                targets: vec![Target::Object(invalid)],
                divisions: vec![],
            }],
        },
    );
    assert_eq!(
        result,
        MagicOutcome::Rejected(crate::CommandRejection::IllegalTargetDecision)
    );
    assert_eq!(
        f.send(
            A,
            MagicCommand::DecisionCancellation {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
            },
        ),
        MagicOutcome::DecisionAborted
    );
    assert_eq!(f.engine.state(), &before);
}

/// An activation whose mana cost the empty pool cannot cover stays unpaid and
/// leaves the source untapped.
fn reject_unpaid(f: &mut Fixture, oracle: &str, target: Option<ObjectId>) {
    let before = f.engine.state().clone();
    let mut result = f.send(
        A,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: f.id(oracle, ZoneKind::Battlefield),
                ability_ordinal: 0,
            },
        },
    );
    if let MagicOutcome::Suspended(decision) = result {
        result = f.send(
            A,
            decision
                .choose_single(Target::Object(target.expect("target")))
                .expect("legal target"),
        );
    }
    let MagicOutcome::SuspendedPayment(payment) = result else {
        panic!("payment: {result:?}")
    };
    let result = f.send(
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection::default()),
        },
    );
    assert!(matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
    assert_eq!(
        f.send(
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::Cancel,
            },
        ),
        MagicOutcome::DecisionAborted
    );
    assert_eq!(f.engine.state(), &before);
}

#[test]
fn canonical_packet_clauses() {
    let mut f = fixture(false);
    let source = f.id(WORMS, ZoneKind::Battlefield);
    let brownie = f.id(BROWNIE, ZoneKind::Battlefield);
    let target = lands(&f)[0];
    reject_target(&mut f, WORMS, 1, brownie);
    reject_target(&mut f, BROWNIE, 0, target);
    for oracle in [BROWNIE, SHADE, STRIDER] {
        reject_unpaid(&mut f, oracle, Some(source));
    }
    restrict(&mut f, source, target);
    f.resolve();
    f.mana();
    f.activate(brownie, 0, Some(source));
    f.resolve();
    assert!(!f.tapped(source));
    assert!(f.tapped(brownie));
    reject_activation(&mut f, BROWNIE, 0);
    for (oracle, expected) in [(SHADE, (3, 4)), (STRIDER, (7, 3))] {
        let creature = f.id(oracle, ZoneKind::Battlefield);
        for _ in 0..2 {
            f.activate(creature, 0, None);
            f.resolve();
        }
        let characteristics = f.engine.current_characteristics(creature).unwrap();
        assert_eq!(
            characteristics.power.map(vizier_core::CheckedI64::get),
            Some(expected.0)
        );
        assert_eq!(
            characteristics.toughness.map(vizier_core::CheckedI64::get),
            Some(expected.1)
        );
    }
    f.next_turn(false);
    for (oracle, expected) in [(SHADE, (1, 2)), (STRIDER, (5, 5))] {
        let characteristics = f
            .engine
            .current_characteristics(f.id(oracle, ZoneKind::Battlefield))
            .unwrap();
        assert_eq!(
            characteristics.power.map(vizier_core::CheckedI64::get),
            Some(expected.0)
        );
        assert_eq!(
            characteristics.toughness.map(vizier_core::CheckedI64::get),
            Some(expected.1)
        );
    }
    f.replay();
}

#[test]
fn effect_admission_hash_and_replay() {
    let mut f = fixture(false);
    let source = f.id(WORMS, ZoneKind::Battlefield);
    let target = lands(&f)[0];
    restrict(&mut f, source, target);
    f.switch(2, source);
    f.resolve();
    assert!(f.tapped(target));
    f.mana();
    f.cast(WORMS);
    let new_source = f.id(WORMS, ZoneKind::Battlefield);
    assert_ne!(new_source, source);
    reject_activation(&mut f, WORMS, 1);
    f.switch(3, new_source);
    f.next_turn(true);
    f.next_turn(true);
    assert!(!f.tapped(target));
    f.replay();
}

#[test]
fn checkpoint_roundtrip_across_duration_boundaries() {
    // Both untap answers begin from one deterministic restricted prefix: its
    // restores before departure, before resolution and while restricted run
    // once, and each answer then continues from that engine with its restored
    // twin, so neither branch loses a boundary the other establishes.
    let mut prefix = fixture(false);
    let source = prefix.id(WORMS, ZoneKind::Battlefield);
    let target = lands(&prefix)[0];
    prefix.checkpoint();
    restrict(&mut prefix, source, target);
    prefix.checkpoint();
    prefix.resolve();
    prefix.checkpoint();
    for keep in [false, true] {
        let mut f = prefix.clone();
        f.next_turn(keep);
        f.next_turn(keep);
        assert_eq!(f.tapped(source), keep);
        // The source is still tapped while that untap step untaps, so the land
        // stays tapped whichever way the optional untap is answered.
        assert!(f.tapped(target));
        f.switch(0, source);
        f.next_turn(false);
        f.next_turn(false);
        assert!(!f.tapped(target));
        f.checkpoint();
        f.replay();
    }
}

#[test]
fn existing_format_compatibility() {
    use vizier_core::{CanonicalEncode, CanonicalHasher, Hash256};
    // Frozen from green base d8cbdf9's Duration canonical traversal and v2
    // protobuf tags. Existing permanent values are deliberately not rewritten.
    let source = ObjectReference::Live(ObjectId::from_parts(3, 7));
    let values = [
        (Duration::Permanent, vec![0x0a, 0x00]),
        (
            Duration::WhileSource(source.clone()),
            vec![0x1a, 6, 0x0a, 4, 8, 3, 16, 7],
        ),
        (
            Duration::WhileSourceRemainsTapped {
                source,
                tap_state_epoch: crate::state::Timestamp(11),
            },
            vec![0x42, 10, 0x0a, 6, 0x0a, 4, 8, 3, 16, 7, 16, 11],
        ),
    ];
    let mut hash = CanonicalHasher::new(b"vizier-duration-compatibility");
    for (duration, bytes) in values {
        duration.encode_canonical(&mut hash);
        let encoded = crate::wire::domain_codec::encode_duration(&duration);
        assert_eq!(encoded.encode_to_vec(), bytes);
        assert_eq!(
            crate::wire::domain_codec::decode_duration(encoded).unwrap(),
            duration
        );
    }
    assert_eq!(
        hash.finish(),
        Hash256([
            206, 80, 34, 151, 145, 61, 153, 29, 79, 245, 117, 33, 207, 48, 86, 224, 105, 53, 158,
            202, 239, 97, 108, 237, 134, 193, 211, 178, 212, 234, 49, 194
        ])
    );
}
