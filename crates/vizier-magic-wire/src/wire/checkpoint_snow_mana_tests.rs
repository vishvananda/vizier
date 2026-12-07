use super::*;
use crate::state::{ManaKind, ObjectReference};
use vizier_magic::{ManaAbilityActivation, ManaPaymentChoice};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCES: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000081001","name":"Snow Source","layout":"normal","type_line":"Snow Artifact","mana_cost":"{0}","oracle_text":"Sacrifice this artifact: Add {B}."}
{"oracle_id":"00000000-0000-4000-8000-000000081002","name":"Ordinary Source","layout":"normal","type_line":"Artifact","mana_cost":"{0}","oracle_text":"{T}: Add {B}."}
{"oracle_id":"00000000-0000-4000-8000-000000081003","name":"Snow Payment","layout":"normal","type_line":"Creature","mana_cost":"{S}","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000081004","name":"Mixed Payment","layout":"normal","type_line":"Creature","mana_cost":"{B}{S}","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000081005","name":"Reversed Payment","layout":"normal","type_line":"Creature","mana_cost":"{S}{B}","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000081006","name":"Copy Source","layout":"normal","type_line":"Enchantment","mana_cost":"{0}","oracle_text":"You may have this enchantment enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types."}
{"oracle_id":"00000000-0000-4000-8000-000000081007","name":"Token Source","layout":"normal","type_line":"Artifact","mana_cost":"{0}","oracle_text":"{0}: Create a 1/1 colorless Insect artifact creature token."}"#;

struct Witness {
    engine: MagicEngine,
    pack: CardPack,
    command: u64,
}
impl Witness {
    fn new() -> Self {
        let pack = CardPack::from_json_lines(SOURCES).unwrap();
        let mut deck = vec![pack.id_for_name("Ordinary Source").unwrap(); 8];
        deck.extend(pack.catalog().cards.iter().map(|card| card.id));
        let engine = MagicEngine::new_with_opening_hands(
            MatchId([6; 16]),
            [51; 32],
            pack.clone(),
            [(A, deck.clone()), (B, deck)],
            pack.catalog().cards.len(),
        )
        .unwrap();
        Self {
            engine,
            pack,
            command: 1,
        }
    }
    fn object(&self, name: &str, zone: ZoneKind) -> ObjectId {
        let definition = self.pack.id_for_name(name).unwrap();
        self.engine
            .state()
            .objects()
            .iter()
            .find_map(|(id, value)| {
                let card = value.representation.card_like()?.card_definition()?;
                let region = self
                    .engine
                    .state()
                    .root_instance()
                    .regions
                    .get(value.location.region)?;
                (card == definition
                    && region.kind == zone
                    && (zone == ZoneKind::Battlefield
                        || region.scope == crate::state::RegionScope::Player(A)))
                .then_some(id)
            })
            .unwrap()
    }
    fn act(&mut self, player: PlayerId, command: MagicCommand) -> MagicOutcome {
        let id = self.command;
        self.command += 1;
        self.engine
            .submit(player_meta(&self.engine, player, id), command)
    }
    fn answer(&mut self, command: MagicCommand) -> MagicOutcome {
        self.engine.submit(
            player_meta(&self.engine, A, self.engine.pending_command_id().unwrap().0),
            command,
        )
    }
    fn cast(&mut self, name: &str) -> MagicOutcome {
        self.act(
            A,
            MagicCommand::CastSpell {
                object: self.object(name, ZoneKind::Hand),
            },
        )
    }
    fn resolve(&mut self) {
        for _ in 0..2 {
            let player = self.engine.project(A).priority.holder.unwrap();
            assert_committed(&self.act(player, MagicCommand::PassPriority));
        }
    }
    fn deploy(&mut self, name: &str) -> ObjectId {
        assert_committed(&self.cast(name));
        self.resolve();
        self.object(name, ZoneKind::Battlefield)
    }
    fn restore(&self) -> MagicEngine {
        let bytes = encode_checkpoint_bytes(&self.engine);
        let restored = decode_checkpoint_bytes(&bytes, self.pack.clone()).unwrap();
        assert_eq!(encode_checkpoint_bytes(&restored), bytes);
        assert_eq!(
            restored.serialization_record(),
            self.engine.serialization_record()
        );
        restored
    }
    fn replay(&self) {
        let batches = self
            .engine
            .batches()
            .iter()
            .map(|batch| {
                let encoded = encode_batch(batch);
                let decoded = decode_batch(
                    wire::CommittedBatch::decode(encoded.encode_to_vec().as_slice()).unwrap(),
                    MatchId([6; 16]),
                )
                .unwrap();
                assert_eq!(decoded, *batch);
                decoded
            })
            .collect::<Vec<_>>();
        assert_eq!(
            MagicEngine::production_replay(
                self.engine.serialization_record().initial_state,
                &batches
            )
            .unwrap(),
            *self.engine.state()
        );
    }
}
fn assert_committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}
fn choice(payment: &PendingManaPaymentDecision, choice: ManaPaymentChoice) -> MagicCommand {
    MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice,
    }
}
fn pending(w: &mut Witness, name: &str) -> PendingManaPaymentDecision {
    let outcome = w.cast(name);
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("payment: {outcome:?}")
    };
    payment
}
fn activate(w: &mut Witness, source: ObjectId) {
    assert_committed(&w.act(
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
    ));
}

#[test]
fn checkpoint_restores_snow_payment_after_departure() {
    let mut w = Witness::new();
    let source = w.deploy("Snow Source");
    w.deploy("Ordinary Source");
    activate(&mut w, source);
    assert!(w.engine.state().objects().get(source).is_none());
    let payment = pending(&mut w, "Mixed Payment");
    let mut restored = w.restore();
    let metadata = player_meta(&w.engine, A, w.engine.pending_command_id().unwrap().0);
    let command = choice(&payment, ManaPaymentChoice::auto_pay());
    let outcome = w.engine.submit(metadata, command.clone());
    assert_committed(&outcome);
    assert_eq!(restored.submit(metadata, command), outcome);
    assert_eq!(restored.state(), w.engine.state());
    assert!(w.engine.state().objects().get(source).is_none());
    w.resolve();
    w.replay();
}

#[test]
fn committed_mana_bytes_replay_without_rederiving_snow() {
    // Frozen pre-repair field contract: snow=false is omitted, never upcast.
    let old = [8, 3, 16, 2, 26, 6, 10, 4, 8, 7, 16, 3, 34, 2, 8, 11, 56, 1];
    let unit = crate::wire::decode_mana(wire::ManaUnit::decode(old.as_slice()).unwrap()).unwrap();
    assert_eq!(unit.kind, ManaKind::Black);
    assert_eq!(unit.amount.get(), 1);
    assert_eq!(
        unit.source,
        ObjectReference::Live(ObjectId::from_parts(7, 3))
    );
    assert_eq!(unit.produced_by.0, 11);
    assert!(!unit.snow);
    assert_eq!(crate::wire::encode_mana(&unit).encode_to_vec(), old);

    for name in ["Snow Source", "Ordinary Source"] {
        let mut w = Witness::new();
        let source = w.deploy(name);
        activate(&mut w, source);
        let units = &w
            .engine
            .state()
            .root_instance()
            .players
            .get(&A)
            .unwrap()
            .mana;
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].kind, ManaKind::Black);
        assert_eq!(units[0].snow, name == "Snow Source");
        if name == "Snow Source" {
            assert!(matches!(units[0].source, ObjectReference::LastKnown(_)));
        }
        w.restore();
        w.replay();
    }
}

#[test]
fn snow_checkpoint_requires_current_state_codec() {
    let w = Witness::new();
    let bytes = encode_checkpoint_bytes(&w.engine);
    let mut checkpoint = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
    assert_eq!(
        checkpoint
            .state
            .as_ref()
            .unwrap()
            .header
            .as_ref()
            .unwrap()
            .state_codec_version,
        crate::state::MTG_STATE_CODEC_VERSION.0
    );
    for retired in [
        44,
        80,
        81,
        82,
        83,
        84,
        85,
        86,
        87,
        88,
        89,
        90,
        91,
        92,
        93,
        94,
        95,
        96,
        97,
        98,
        99,
        100,
        101,
        102,
        103,
        104,
        105,
        106,
        107,
        108,
        109,
        110,
        111,
        112,
        113,
        114,
        115,
        116,
        117,
        118,
        119,
        120,
        121,
        122,
        123,
        124,
        130,
        131,
        crate::state::MTG_STATE_CODEC_VERSION.0 - 1,
    ] {
        checkpoint
            .state
            .as_mut()
            .unwrap()
            .header
            .as_mut()
            .unwrap()
            .state_codec_version = retired;
        assert!(decode_checkpoint_bytes(&checkpoint.encode_to_vec(), w.pack.clone()).is_err());
    }
    w.restore();
}

#[test]
fn mixed_snow_payment_checkpoint_and_replay() {
    for name in ["Mixed Payment", "Reversed Payment"] {
        for reverse in [false, true] {
            let mut w = Witness::new();
            let snow = w.deploy("Snow Source");
            let ordinary = w.deploy("Ordinary Source");
            let payment = pending(&mut w, name);
            let order = if reverse {
                [ordinary, snow]
            } else {
                [snow, ordinary]
            };
            // Both sources in one payment, in the order named.
            let sources = order
                .into_iter()
                .map(|source| {
                    payment
                        .sources
                        .iter()
                        .copied()
                        .find(|a| a.source == source)
                        .unwrap()
                })
                .collect();
            assert_committed(&w.answer(choice(
                &payment,
                ManaPaymentChoice::Pay(crate::PaymentSelection {
                    sources,
                    ..crate::PaymentSelection::default()
                }),
            )));
            w.resolve();
            w.restore();
            w.replay();
        }
    }
}

#[test]
fn token_copy_lki_checkpoint_preserves_characteristics() {
    let mut w = Witness::new();
    let source = w.deploy("Snow Source");
    assert_committed(&w.cast("Copy Source"));
    assert_committed(&w.act(A, MagicCommand::PassPriority));
    let MagicOutcome::SuspendedObjectChoice(pending) = w.act(B, MagicCommand::PassPriority) else {
        panic!("copy decision")
    };
    w.engine = w.restore();
    assert_committed(&w.answer(pending.choose(source).unwrap()));
    let copy = w.object("Copy Source", ZoneKind::Battlefield);
    w.restore();
    activate(&mut w, copy);
    assert!(w.engine.state().objects().get(copy).is_none());
    assert!(
        w.engine
            .state()
            .root_instance()
            .players
            .get(&A)
            .unwrap()
            .mana[0]
            .snow
    );
    let maker = w.deploy("Token Source");
    assert_committed(&w.act(
        A,
        MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source: maker,
                ability_ordinal: 0,
            },
        },
    ));
    w.resolve();
    let tokens = w
        .engine
        .state()
        .objects()
        .iter()
        .filter(|(_, object)| {
            matches!(
                object
                    .representation
                    .card_like()
                    .map(|card| &card.substrate),
                Some(crate::state::CardSubstrate::Token { .. })
            )
        })
        .count();
    assert_eq!(tokens, 1);
    w.restore();
    w.replay();
}
