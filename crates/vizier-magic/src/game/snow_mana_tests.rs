use super::*;
use crate::state::{DamageState, PermanentState, RegionPlacement, ZoneChangeRequest};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
const CANONICAL: &str = include_str!("../../../../fixtures/cards/sets/ICE/candidates.jsonl");
pub(super) const BASICS: [&str; 5] = [
    "Snow-Covered Plains",
    "Snow-Covered Island",
    "Snow-Covered Swamp",
    "Snow-Covered Mountain",
    "Snow-Covered Forest",
];

pub(super) fn pack() -> CardPack {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        let names = ["Plains", "Island", "Swamp", "Mountain", "Forest", "Centaur Archer", "Minion of Tevesh Szat", "Folk of the Pines"];
        let mut lines = CANONICAL.lines().filter(|line| {
            BASICS.iter().chain(&names).any(|name| line.contains(&format!("\"name\":\"{name}\"")))
        }).map(str::to_owned).collect::<Vec<_>>();
        for (index, (name, types, cost, text)) in [
            ("Snow Spell", "Creature", "{S}", ""),
            ("Black Snow Spell", "Creature", "{B}{S}", ""),
            ("Snow Black Spell", "Creature", "{S}{B}", ""),
            ("Snow Well", "Snow Artifact", "{0}", "{T}: Add {B}."),
            ("Ordinary Well", "Artifact", "{0}", "{T}: Add {B}."),
            ("Snowfall", "Enchantment", "{2}{U}", "Cumulative upkeep {U}\\nWhenever an Island is tapped for mana, its controller may add an additional {U}. If that Island is snow, its controller may add an additional {U}{U} instead. Spend this mana only to pay cumulative upkeep costs."),
            ("Snow Sacrifice", "Snow Artifact", "{0}", "Sacrifice this artifact: Add {B}."),
            ("Snow Ritual", "Snow Instant", "{0}", "Add {B}."),
            ("Ordinary Ritual", "Instant", "{0}", "Add {B}."),
            ("Snow Flare", "Snow Enchantment", "{0}", "Whenever a player taps a land for mana, that player adds one mana of any type that land produced."),
            ("Ordinary Flare", "Enchantment", "{0}", "Whenever a player taps a land for mana, that player adds one mana of any type that land produced."),
            ("Flyer", "Creature", "{0}", "Flying"),
            ("Token Maker", "Artifact", "{0}", "{0}: Create a 1/1 colorless Insect artifact creature token."),
            ("Ground Creature", "Creature", "{0}", ""),
            ("Copy Relic", "Enchantment", "{0}", "You may have this enchantment enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types."),
            ("Snow Copy Relic", "Snow Enchantment", "{0}", "You may have this enchantment enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types."),
            ("Meek Aegis", "Artifact", "{0}", "{1}, {T}: Target 1/1 creature gets +1/+2 until end of turn."),
            ("Noting Amulet", "Artifact", "{0}", "{1}, {T}: Put a charge counter on this artifact. Note the type of mana spent to pay this activation cost. Activate only if there are no charge counters on this artifact.\\n{T}, Remove a charge counter from this artifact: Add one mana of this artifact's last noted type."),
            ("Second Noting Amulet", "Artifact", "{0}", "{1}, {T}: Put a charge counter on this artifact. Note the type of mana spent to pay this activation cost. Activate only if there are no charge counters on this artifact.\\n{T}, Remove a charge counter from this artifact: Add one mana of this artifact's last noted type."),
            ("Swamp Farmer", "Creature", "{0}", "{T}: Target land becomes a Swamp until its controller's next untap step."),
            ("Second Swamp Farmer", "Creature", "{0}", "{T}: Target land becomes a Swamp until its controller's next untap step."),
        ].into_iter().enumerate() {
            let keywords = if text == "Flying" { r#","keywords":["Flying"]"# } else { "" };
            let stats = if types.contains("Creature") { r#","power":"2","toughness":"4""# } else { "" };
            lines.push(format!(r#"{{"oracle_id":"00000000-0000-4000-8000-{:012}","name":"{name}","layout":"normal","mana_cost":"{cost}","type_line":"{types}","oracle_text":"{text}"{keywords}{stats}}}"#, 80000 + index));
        }
        let bounce = include_str!("../../../../fixtures/cards/supported-playtest.jsonl").lines()
            .find(|line| line.contains("\"name\":\"Unsummon\"")).unwrap()
            .replace("\"name\":\"Unsummon\"", "\"name\":\"Return Creature\"")
            .replace("\"mana_cost\":\"{U}\"", "\"mana_cost\":\"{0}\"");
        lines.push(bounce);
        CardPack::from_json_lines(&lines.join("\n")).unwrap()
    }).clone()
}

pub(super) struct Witness {
    pub engine: MagicEngine,
    pub command: u64,
}
impl Witness {
    pub fn new() -> Self {
        let pack = pack();
        let mut deck = vec![pack.id_for_name("Ground Creature").unwrap(); 12];
        deck.extend(pack.catalog().cards.iter().map(|card| card.id));
        let opening = pack.catalog().cards.len();
        let engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"snow-foundation!"),
            [31; 32],
            pack,
            [(A, deck.clone()), (B, deck)],
            opening,
        )
        .unwrap();
        Self { engine, command: 1 }
    }
    pub fn object(&self, name: &str, zone: ZoneKind) -> ObjectId {
        let definition = self.engine.pack.id_for_name(name).unwrap();
        self.engine
            .objects_in(
                self.engine
                    .location(zone, (zone != ZoneKind::Battlefield).then_some(A)),
            )
            .iter()
            .copied()
            .find(|object| self.engine.card_definition(*object) == Some(definition))
            .unwrap()
    }
    pub fn act(&mut self, player: PlayerId, command: MagicCommand) -> MagicOutcome {
        let id = self.command;
        self.command += 1;
        self.run(player, id, command)
    }
    pub fn resolve(&mut self) {
        for _ in 0..2 {
            let player = self.engine.priority_holder().unwrap();
            committed(&self.act(player, MagicCommand::PassPriority));
        }
    }
    pub fn permanent(&mut self, name: &str) -> ObjectId {
        let object = self.object(name, ZoneKind::Hand);
        let timestamp = self.engine.state.next_timestamp;
        self.move_object(
            object,
            ZoneKind::Battlefield,
            ObjectRole::Permanent(PermanentState {
                base_controller: A,
                controlled_since: Timestamp(0),
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: 0.into(),
                    deathtouch_sources: vec![],
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
        )
    }
    pub fn move_object(&mut self, object: ObjectId, zone: ZoneKind, role: ObjectRole) -> ObjectId {
        let owner = matches!(
            zone,
            ZoneKind::Library | ZoneKind::Hand | ZoneKind::Graveyard
        )
        .then(|| self.engine.owner(object).expect("owned zone object"));
        let batch = self
            .engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                object,
                self.engine.state.active_game_id(),
                self.engine.location(zone, owner),
                RegionPlacement::Top,
                role,
            )])
            .unwrap();
        let successor = batch.transitions[0].successors[0].object.id;
        committed(&self.engine.commit(
            meta(&self.engine, A, self.command),
            RulesSource::Rule(RuleTag(997)),
            vec![MagicEventKind::ZoneChanged(batch)],
        ));
        self.command += 1;
        successor
    }
    pub fn mana(&mut self, source: ObjectId) {
        let mut outcome = self.act(
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
        while let MagicOutcome::SuspendedModes(pending) = outcome {
            // This fixture accepts the optional triggered mana. It never
            // sees a multi-type activation.
            let [_, accept] = pending.modes.as_slice() else {
                panic!("expected a choice between declining and accepting mana");
            };
            outcome = self.answer(A, pending.choose_modes(vec![*accept]).unwrap());
        }
        committed(&outcome);
    }
    pub fn cast(&mut self, name: &str) -> MagicOutcome {
        let outcome = self.act(
            A,
            MagicCommand::CastSpell {
                object: self.object(name, ZoneKind::Hand),
            },
        );
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            self.answer(
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            )
        } else {
            outcome
        }
    }
    pub fn replay(&self) {
        assert_eq!(
            MagicEngine::production_replay(
                self.engine.initial_state().clone(),
                self.engine.batches()
            )
            .unwrap(),
            self.engine.state
        );
    }
}

#[test]
fn canonical_five_snow_basics_pay_snow() {
    for (name, kind) in BASICS.into_iter().zip([
        ManaKind::White,
        ManaKind::Blue,
        ManaKind::Black,
        ManaKind::Red,
        ManaKind::Green,
    ]) {
        for manual in [false, true] {
            let mut w = Witness::new();
            let source = w.permanent(name);
            if manual {
                w.mana(source);
                let pool = &w.engine.player(A).unwrap().mana;
                assert_eq!(pool.len(), 1);
                assert_eq!(pool[0].kind, kind);
                assert!(pool[0].snow);
            }
            committed(&w.cast("Snow Spell"));
            w.resolve();
            assert!(w.engine.player(A).unwrap().mana.is_empty());
            let ObjectRole::Permanent(permanent) =
                &w.engine.state.objects().get(source).unwrap().role
            else {
                panic!()
            };
            assert!(permanent.tapped);
            w.object("Snow Spell", ZoneKind::Battlefield);
            w.replay();
        }
    }

    let mut accepted = Witness::new();
    let snowfall = accepted.permanent("Snowfall");
    let island = accepted.permanent("Snow-Covered Island");
    accepted.mana(island);
    let pool = &accepted.engine.player(A).expect("player").mana;
    assert_eq!(pool.len(), 2);
    assert_eq!(pool[0].source, ObjectReference::Live(island));
    assert_eq!(pool[0].amount.get(), 1);
    assert!(pool[0].restrictions.is_empty());
    assert_eq!(pool[1].source, ObjectReference::Live(snowfall));
    assert_eq!(pool[1].kind, ManaKind::Blue);
    assert_eq!(pool[1].amount.get(), 2);
    assert_eq!(
        pool[1]
            .restrictions
            .iter()
            .map(|restriction| restriction.definition())
            .collect::<Vec<_>>(),
        [Some(
            vizier_content_magic::ManaSpendRestrictionDefinition::cumulative_upkeep()
        )]
    );
    assert!(accepted.engine.stack_objects().is_empty());
    accepted.replay();

    let mut declined = Witness::new();
    declined.permanent("Snowfall");
    let island = declined.permanent("Snow-Covered Island");
    committed(&declined.act(
        A,
        MagicCommand::ActivateManaAbilityWithTriggeredMana {
            activation: ManaAbilityActivation {
                source: island,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
            accepted: Vec::new(),
        },
    ));
    let pool = &declined.engine.player(A).expect("player").mana;
    assert_eq!(pool.len(), 1);
    assert_eq!(pool[0].source, ObjectReference::Live(island));
    assert!(declined.engine.stack_objects().is_empty());
    declined.replay();
}

#[test]
fn snowfall_remainder_stays_restricted_after_source_departure() {
    use crate::game::mana::{ManaSpendKind, ManaSpendPermissions, UnlimitedMana, spend_mana};
    use crate::state::ManaRequirement;

    let mut witness = Witness::new();
    let snowfall = witness.permanent("Snowfall");
    let island = witness.permanent("Snow-Covered Island");
    witness.mana(island);
    witness.move_object(snowfall, ZoneKind::Graveyard, ObjectRole::ZoneCard);

    let restricted = witness
        .engine
        .player(A)
        .expect("player")
        .mana
        .iter()
        .find(|unit| !unit.restrictions.is_empty())
        .expect("Snowfall mana")
        .clone();
    assert!(matches!(restricted.source, ObjectReference::LastKnown(_)));

    let payment = spend_mana(
        &[restricted],
        &[ManaRequirement::Generic(1.into())],
        &ManaSpendKind::CumulativeUpkeep,
        &ManaSpendPermissions::default(),
        UnlimitedMana::default(),
    )
    .expect("restricted mana pays cumulative upkeep");
    assert_eq!(payment.remaining.len(), 1);
    assert_eq!(payment.remaining[0].amount.get(), 1);
    assert_eq!(payment.remaining[0].restrictions.len(), 1);
    assert!(
        spend_mana(
            &payment.remaining,
            &[ManaRequirement::Generic(1.into())],
            &ManaSpendKind::Other,
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        )
        .is_none(),
        "partially spent Snowfall mana cannot escape its restriction"
    );
    witness.replay();
}

#[test]
fn ordinary_sources_reject_snow() {
    for name in [
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Ordinary Well",
    ] {
        let mut w = Witness::new();
        let source = w.permanent(name);
        w.mana(source);
        assert!(
            w.engine
                .player(A)
                .unwrap()
                .mana
                .iter()
                .all(|unit| !unit.snow)
        );
        assert!(!matches!(w.cast("Snow Spell"), MagicOutcome::Committed(_)));
    }
}

#[test]
fn producers_use_actual_source() {
    for (land_name, flare_name, expected) in [
        ("Swamp", "Snow Flare", [false, true]),
        ("Snow-Covered Swamp", "Ordinary Flare", [true, false]),
    ] {
        let mut w = Witness::new();
        let land = w.permanent(land_name);
        let flare = w.permanent(flare_name);
        w.mana(land);
        let pool = &w.engine.player(A).unwrap().mana;
        assert_eq!(
            pool.iter().map(|unit| unit.snow).collect::<Vec<_>>(),
            expected
        );
        assert_eq!(pool[0].source, ObjectReference::Live(land));
        assert_eq!(pool[1].source, ObjectReference::Live(flare));
        committed(&w.cast("Black Snow Spell"));
        w.resolve();
        w.replay();
    }
    for (name, expected) in [("Snow Ritual", true), ("Ordinary Ritual", false)] {
        let mut w = Witness::new();
        committed(&w.cast(name));
        w.resolve();
        assert_eq!(w.engine.player(A).unwrap().mana[0].snow, expected);
        w.replay();
    }
    let mut w = Witness::new();
    let source = w.permanent("Snow Sacrifice");
    w.mana(source);
    assert!(w.engine.state.objects().get(source).is_none());
    assert!(w.engine.player(A).unwrap().mana[0].snow);
    committed(&w.cast("Snow Spell"));
    w.resolve();
    w.replay();
}

#[test]
fn canonical_hash_commits_produced_snow() {
    let mut w = Witness::new();
    let source = w.permanent("Snow Well");
    w.mana(source);
    let snow = w.engine.state.canonical_hash();
    let mut ordinary = w.engine.state.clone();
    ordinary
        .instances
        .get_mut(ordinary.root_game)
        .unwrap()
        .players
        .get_mut(&A)
        .unwrap()
        .mana[0]
        .snow = false;
    assert_ne!(ordinary.canonical_hash(), snow);
    w.replay();
}

#[test]
fn copy_and_departure_preserve_provenance() {
    for (original_name, copy_name, snow) in [
        ("Snow Well", "Copy Relic", true),
        ("Ordinary Well", "Snow Copy Relic", false),
    ] {
        let mut w = Witness::new();
        let original = w.permanent(original_name);
        committed(&w.cast(copy_name));
        committed(&w.act(A, MagicCommand::PassPriority));
        let MagicOutcome::SuspendedObjectChoice(choice) = w.act(B, MagicCommand::PassPriority)
        else {
            panic!("copy choice")
        };
        let id = w.engine.pending_command_id().unwrap().0;
        committed(
            &w.engine
                .submit(meta(&w.engine, A, id), choice.choose(original).unwrap()),
        );
        let copy = w.object(copy_name, ZoneKind::Battlefield);
        assert_eq!(
            w.engine
                .rules_query()
                .source_is_snow(&ObjectReference::Live(copy))
                .unwrap(),
            snow
        );
        w.mana(copy);
        assert_eq!(w.engine.player(A).unwrap().mana[0].snow, snow);
        let returned = w.move_object(copy, ZoneKind::Hand, ObjectRole::ZoneCard);
        assert_ne!(returned, copy);
        let pool = &w.engine.player(A).unwrap().mana;
        assert_eq!(pool[0].snow, snow);
        assert!(matches!(pool[0].source, ObjectReference::LastKnown(_)));
        assert_eq!(
            w.engine
                .rules_query()
                .source_is_snow(&pool[0].source)
                .unwrap(),
            snow
        );
        assert_eq!(
            w.engine
                .rules_query()
                .source_is_snow(&ObjectReference::Live(returned))
                .unwrap(),
            !snow
        );
        let alternative = w.permanent(if snow { "Ordinary Well" } else { "Snow Well" });
        committed(&w.cast(copy_name));
        committed(&w.act(A, MagicCommand::PassPriority));
        let MagicOutcome::SuspendedObjectChoice(choice) = w.act(B, MagicCommand::PassPriority)
        else {
            panic!("reentry copy")
        };
        committed(&w.answer(A, choice.choose(alternative).unwrap()));
        let reentered = w.object(copy_name, ZoneKind::Battlefield);
        assert_ne!(reentered, copy);
        w.mana(reentered);
        let pool = &w.engine.player(A).unwrap().mana;
        assert_eq!(
            pool.iter().map(|unit| unit.snow).collect::<Vec<_>>(),
            [snow, !snow]
        );
        assert_ne!(pool[0].source, pool[1].source);

        w.replay();
    }
}

impl Witness {
    pub fn answer(&mut self, player: PlayerId, command: MagicCommand) -> MagicOutcome {
        self.run(player, self.engine.pending_command_id().unwrap().0, command)
    }
    /// Answers the decision in flight, and pays a payment it opens with the
    /// floating mana.
    pub fn answer_paid(&mut self, player: PlayerId, command: MagicCommand) -> MagicOutcome {
        let mut outcome = self.answer(player, command);
        while let MagicOutcome::SuspendedPayment(pending) = &outcome {
            let Some(step) = crate::game::test_support::floating_step(&self.engine, pending) else {
                break;
            };
            let paying = pending.player;
            outcome = self.answer(paying, step);
        }
        outcome
    }
    fn run(&mut self, player: PlayerId, id: u64, command: MagicCommand) -> MagicOutcome {
        let mut production = self.engine.clone();
        production.set_execution_mode(ExecutionMode::Production);
        let metadata = meta(&self.engine, player, id);
        let outcome = self.engine.submit(metadata, command.clone());
        assert_eq!(production.submit(metadata, command), outcome);
        assert_eq!(production.state(), self.engine.state());
        assert_eq!(production.batches(), self.engine.batches());
        outcome
    }

    pub fn stock_libraries(&mut self) {
        for player in [A, B] {
            let hand = self
                .engine
                .objects_in(self.engine.location(ZoneKind::Hand, Some(player)))
                .to_vec();
            for object in hand {
                self.move_object(object, ZoneKind::Library, ObjectRole::ZoneCard);
            }
        }
    }
    pub fn finish_turn(&mut self) {
        let active = self.engine.project(A).turn.active_player.unwrap();
        for _ in 0..100 {
            let view = self.engine.project(A);
            if view.turn.active_player != Some(active) {
                return;
            }
            if let Some(holder) = view.priority.holder {
                committed(&self.act(holder, MagicCommand::PassPriority));
            } else if view.turn.step == Some(StepKind::DeclareBlockers) {
                committed(&self.act(
                    if active == A { B } else { A },
                    MagicCommand::DeclareBlockers { blocks: vec![] },
                ));
            } else {
                assert_eq!(view.turn.step, Some(StepKind::DeclareAttackers));
                committed(&self.act(
                    active,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: vec![],
                        defender: if active == A { B } else { A },
                        bands: vec![],
                    },
                ));
            }
        }
        panic!("bounded turn did not finish")
    }
}

#[test]
fn snow_mana_is_game_scoped() {
    let mut w = Witness::new();
    let source = w.permanent("Snow Well");
    let parent = w.engine.state.active_flow_address();
    w.mana(source);
    let incoming = w.object("Snow-Covered Swamp", ZoneKind::Hand);
    super::instance_isolation::select_child(&mut w.engine);
    let child_source =
        super::instance_isolation::move_card(&mut w.engine, incoming, ZoneKind::Battlefield);
    assert!(w.engine.player(A).unwrap().mana.is_empty());
    let query = w.engine.rules_query();
    assert!(
        query
            .source_is_snow(&ObjectReference::Live(source))
            .is_err()
    );
    assert!(
        query
            .source_is_snow(&ObjectReference::Live(child_source))
            .unwrap()
    );
    let query = crate::game::query::RulesQuery::for_engine_flow(&w.engine, parent).unwrap();
    assert!(
        query
            .source_is_snow(&ObjectReference::Live(child_source))
            .is_err()
    );
    assert!(query.player(A).unwrap().mana[0].snow);
    w.mana(child_source);
    assert!(w.engine.player(A).unwrap().mana[0].snow);
    w.replay();
}

#[test]
fn token_representation_preserves_snow_provenance() {
    let mut w = Witness::new();
    let original = w.permanent("Snow Well");
    let maker = w.permanent("Token Maker");
    let token_definition = w.engine.pack.catalog().tokens[0].id;
    let mut events = crate::game::token_creation::plan(
        &w.engine,
        &ObjectReference::Live(maker),
        A,
        token_definition,
        1,
    )
    .unwrap();
    let MagicEventKind::ObjectCreated { object, .. } = &mut events[0] else {
        panic!()
    };
    let token = object.id;
    let crate::state::Representation::CardLike(card) = &mut object.representation else {
        panic!()
    };
    // Copy a whole typed characteristic record, preserving the token substrate.
    card.copy = Some(Box::new(crate::state::CopyState {
        copiable: crate::state::derive_copiable_values(
            &w.engine.state,
            w.engine.pack.catalog(),
            &w.engine.characteristic_rules,
            original,
        )
        .unwrap(),
        copied_from: ObjectReference::Live(original),
        creator: None,
        established_at: w.engine.state.next_timestamp,
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));
    committed(&w.engine.commit(
        meta(&w.engine, A, w.command),
        RulesSource::Rule(RuleTag(997)),
        events,
    ));
    w.command += 1;
    assert!(
        w.engine
            .rules_query()
            .source_is_snow(&ObjectReference::Live(token))
            .unwrap()
    );
    assert!(
        w.engine
            .available_mana_abilities(A)
            .iter()
            .any(|activation| activation.source == token),
        "the copied snow artifact's mana ability belongs to the token"
    );
    let event = crate::game::core_action_plan::resource_mutation(
        w.engine.rules_query(),
        ObjectReference::Live(token),
        A,
        ManaKind::Black,
        1,
        &[],
    )
    .unwrap();
    committed(&w.engine.commit(
        meta(&w.engine, A, w.command),
        RulesSource::Rule(RuleTag(997)),
        vec![event],
    ));
    w.command += 1;
    assert!(w.engine.player(A).unwrap().mana[0].snow);
    let restored = MagicEngine::from_serialization_record(
        w.engine.pack.clone(),
        w.engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(restored.state(), w.engine.state());
    w.move_object(token, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    let source = w.engine.player(A).unwrap().mana[0].source.clone();
    assert!(matches!(source, ObjectReference::LastKnown(_)));
    assert!(w.engine.rules_query().source_is_snow(&source).unwrap());
    w.replay();
}
