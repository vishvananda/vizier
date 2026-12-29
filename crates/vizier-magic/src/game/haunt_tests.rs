//! End-to-end haunt, public view wire round trips and independent recipient roots.
use crate::game::hand_discard_player_view_tests::{
    pass, submit, view_roundtrip_and_root, wire_pack,
};
use mtg::state::{PhaseKind, ZoneKind};
use mtg::{MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire as mtg;

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "Generic Haunt Subject";
const HAUNTED: &str = "Generic Haunted Subject";
const OTHER: &str = "Generic Unrelated Subject";
const ENCHANTMENT: &str = "Generic Haunt Enchantment";
const KILL: &str = "Generic Haunt Destroy";
const BOUNCE: &str = "Generic Haunt Response";

struct Fixture {
    engine: MagicEngine,
    id: u64,
}
impl Fixture {
    fn new() -> Self {
        Self::with_spell(false)
    }

    fn with_spell(spell: bool) -> Self {
        let cards = [
            (
                SOURCE,
                if spell { "Sorcery" } else { "Creature" },
                if spell {
                    "Destroy target enchantment.\nHaunt (When this spell card is put into a graveyard after resolving, exile it haunting target creature.)\nWhen the creature this card haunts dies, destroy target enchantment."
                } else {
                    "Haunt\nWhen this creature enters or the creature it haunts dies, destroy target enchantment."
                },
            ),
            (HAUNTED, "Creature", ""),
            (OTHER, "Creature", ""),
            (ENCHANTMENT, "Enchantment", "{0}: You gain 1 life."),
            (KILL, "Instant", "Destroy target creature."),
            (
                BOUNCE,
                "Instant",
                if spell {
                    "Destroy target enchantment."
                } else {
                    "Return target creature to its owner's hand."
                },
            ),
        ];
        let source = cards.iter().enumerate().map(|(i, (name, kind, text))| {
            let mut json = serde_json::json!({"oracle_id":format!("00000000-0000-4000-8000-{:012x}", 0xb550+i),
                "name":name,"layout":"normal","mana_cost":"{0}","type_line":kind,"oracle_text":text});
            if *kind == "Creature" { json["power"] = "2".into(); json["toughness"] = "3".into(); }
            json.to_string()
        }).collect::<Vec<_>>().join("\n");
        let pack = wire_pack(&source);
        let mut rows = vec![
            (SOURCE, A, ZoneKind::Hand),
            (HAUNTED, B, ZoneKind::Battlefield),
            (OTHER, B, ZoneKind::Battlefield),
            (ENCHANTMENT, B, ZoneKind::Battlefield),
            (ENCHANTMENT, B, ZoneKind::Battlefield),
            (KILL, A, ZoneKind::Hand),
            (KILL, A, ZoneKind::Hand),
            (BOUNCE, A, ZoneKind::Hand),
        ];
        for player in [A, B] {
            rows.extend(std::iter::repeat_n((OTHER, player, ZoneKind::Library), 4));
        }
        let cards = rows
            .into_iter()
            .map(|(name, owner, zone)| mtg::PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let engine = MagicEngine::new_puzzle(
            MatchId([55; 16]),
            [55; 32],
            pack,
            &mtg::PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut fixture = Self { engine, id: 1 };
        while fixture
            .engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            != PhaseKind::PrecombatMain
            || fixture
                .engine
                .state()
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .step
                .is_some()
        {
            assert!(matches!(
                pass(&mut fixture.engine, &mut fixture.id),
                MagicOutcome::Committed(_)
            ));
        }
        fixture.paired("initial");
        if !spell {
            let source = fixture.object(SOURCE, A, ZoneKind::Hand);
            assert!(matches!(
                submit(
                    &mut fixture.engine,
                    &mut fixture.id,
                    A,
                    MagicCommand::CastSpell { object: source }
                ),
                MagicOutcome::Committed(_)
            ));
            fixture.resolve();
            let enchantment = fixture.object(ENCHANTMENT, B, ZoneKind::Battlefield);
            fixture.choose(enchantment, "entry");
            fixture.resolve();
            fixture.paired("entry-resolved");
        }
        fixture
    }
    fn object(&self, name: &str, owner: PlayerId, zone: ZoneKind) -> ObjectId {
        let context = self.engine.state().active_flow_context().unwrap();
        let private = matches!(
            zone,
            ZoneKind::Hand | ZoneKind::Library | ZoneKind::Graveyard
        );
        let location = context.location(zone, private.then_some(owner)).unwrap();
        context
            .objects_in(location)
            .unwrap()
            .iter()
            .copied()
            .find(|object| {
                self.engine
                    .state()
                    .active_objects()
                    .find(|(id, _)| id == object)
                    .is_some_and(|(_, state)| {
                        state
                            .representation
                            .card_like()
                            .and_then(mtg::state::CardLikeRepresentation::card_definition)
                            == self.engine.card_pack().id_for_name(name)
                    })
            })
            .unwrap()
    }
    fn paired(&self, stage: &str) {
        for viewer in [A, B] {
            mtg::fault_capture::arm();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                view_roundtrip_and_root(&self.engine, viewer, "haunt", stage);
            }));
            let notes = mtg::fault_capture::notes();
            mtg::fault_capture::disarm();
            assert!(
                result.is_ok(),
                "haunt stage {stage}, viewer {viewer:?}: {notes:?}"
            );
        }
    }
    fn cast(&mut self, name: &str, target: ObjectId) {
        let object = self.object(name, A, ZoneKind::Hand);
        let outcome = submit(
            &mut self.engine,
            &mut self.id,
            A,
            MagicCommand::CastSpell { object },
        );
        let MagicOutcome::Suspended(choice) = outcome else {
            panic!("target: {outcome:?}");
        };
        assert!(matches!(
            submit(
                &mut self.engine,
                &mut self.id,
                A,
                choice.choose_single(Target::Object(target)).unwrap()
            ),
            MagicOutcome::Committed(_)
        ));
    }
    fn resolve(&mut self) {
        for _ in 0..2 {
            assert!(matches!(
                pass(&mut self.engine, &mut self.id),
                MagicOutcome::Committed(_)
            ));
        }
    }
    fn choose(&mut self, target: ObjectId, stage: &str) {
        let choice = self.engine.pending_target_decision().unwrap_or_else(|| {
            panic!(
                "missing {stage} target; priority {:?}; triggers {:?}; stack {:?}; notes {:?}",
                self.engine
                    .state()
                    .active_flow_context()
                    .unwrap()
                    .flow()
                    .priority,
                self.engine
                    .state()
                    .active_flow_context()
                    .unwrap()
                    .flow()
                    .pending_triggers,
                self.engine
                    .project_with(&mut mtg::ViewerProjection::for_player_view(A, 7))
                    .stack,
                mtg::fault_capture::notes()
            )
        });
        self.id = self.engine.pending_command_id().unwrap().0;
        self.paired("trigger-target-choice");
        let command = choice.choose_single(Target::Object(target)).unwrap();
        self.engine
            .player_view_action_for_command(
                &mut mtg::ViewerProjection::for_player_view(A, 7),
                A,
                &command,
            )
            .unwrap();
        assert!(matches!(
            submit(&mut self.engine, &mut self.id, A, command),
            MagicOutcome::Committed(_)
        ));
        self.paired("trigger-announced");
    }
    fn link(&mut self) {
        let subject = self.object(SOURCE, A, ZoneKind::Battlefield);
        let haunted = self.object(HAUNTED, B, ZoneKind::Battlefield);
        self.cast(KILL, subject);
        self.resolve();
        self.choose(haunted, "haunt");
        self.resolve();
        self.object(SOURCE, A, ZoneKind::Exile);
        self.paired("linked-exile");
    }
}

fn haunt_replays_and_roundtrips_both_recipients_through_death_and_payoff() {
    let mut fixture = Fixture::new();
    fixture.link();
    let record = fixture.engine.serialization_record();
    let restored =
        MagicEngine::from_serialization_record(fixture.engine.card_pack().clone(), record.clone())
            .unwrap();
    assert_eq!(restored.serialization_record(), record);
    let haunted = fixture.object(HAUNTED, B, ZoneKind::Battlefield);
    let enchantment = fixture.object(ENCHANTMENT, B, ZoneKind::Battlefield);
    fixture.cast(KILL, haunted);
    fixture.resolve();
    fixture.choose(enchantment, "payoff");
    fixture.resolve();
    fixture.object(ENCHANTMENT, B, ZoneKind::Graveyard);
    fixture.object(SOURCE, A, ZoneKind::Exile);
    fixture.paired("payoff-resolved");
}

fn haunt_ignores_unrelated_death_and_ends_when_haunted_leaves() {
    for bounce in [false, true] {
        let mut fixture = Fixture::new();
        fixture.link();
        if bounce {
            let haunted = fixture.object(HAUNTED, B, ZoneKind::Battlefield);
            fixture.cast(BOUNCE, haunted);
            fixture.resolve();
            fixture.object(HAUNTED, B, ZoneKind::Hand);
        }
        let other = fixture.object(OTHER, B, ZoneKind::Battlefield);
        fixture.cast(KILL, other);
        fixture.resolve();
        assert!(fixture.engine.pending_target_decision().is_none());
        fixture.object(ENCHANTMENT, B, ZoneKind::Battlefield);
        fixture.paired("unrelated-death");
    }
}

fn a_resolving_spell_haunts_and_its_payoff_roundtrips_both_recipients() {
    let mut fixture = Fixture::with_spell(true);
    let first = fixture.object(ENCHANTMENT, B, ZoneKind::Battlefield);
    fixture.cast(SOURCE, first);
    fixture.resolve();
    let haunted = fixture.object(HAUNTED, B, ZoneKind::Battlefield);
    fixture.choose(haunted, "resolved-spell haunt");
    fixture.resolve();
    fixture.object(SOURCE, A, ZoneKind::Exile);
    fixture.paired("resolved-spell-linked");
    let enchantment = fixture.object(ENCHANTMENT, B, ZoneKind::Battlefield);
    fixture.cast(KILL, haunted);
    fixture.resolve();
    fixture.choose(enchantment, "resolved-spell payoff");
    fixture.resolve();
    fixture.object(ENCHANTMENT, B, ZoneKind::Graveyard);
    fixture.paired("resolved-spell-payoff");
}

fn a_spell_with_no_legal_targets_never_haunts() {
    let mut fixture = Fixture::with_spell(true);
    let target = fixture.object(ENCHANTMENT, B, ZoneKind::Battlefield);
    fixture.cast(SOURCE, target);
    fixture.paired("haunt-spell-announced");
    fixture.cast(BOUNCE, target);
    fixture.resolve();
    fixture.resolve();
    assert!(
        fixture.engine.pending_target_decision().is_none(),
        "a spell that does not resolve must not trigger haunt"
    );
    fixture.object(SOURCE, A, ZoneKind::Graveyard);
    fixture.paired("all-targets-illegal");
}

pub(crate) fn assert_support() {
    a_resolving_spell_haunts_and_its_payoff_roundtrips_both_recipients();
    a_spell_with_no_legal_targets_never_haunts();
    haunt_replays_and_roundtrips_both_recipients_through_death_and_payoff();
    haunt_ignores_unrelated_death_and_ends_when_haunted_leaves();
}

#[test]
fn resolving_trigger_keeps_explicit_source_beside_an_observed_creature() {
    use crate::game::evaluator::RuntimeValue;
    use crate::state::{
        AbilityInstanceId, ObjectReference, PaymentRecord, StackAbilityKind, StackAbilityState,
        StackChoices, TriggerId, TypedValue,
    };
    use vizier_rules::{Operation, Program, ProgramKind, Register, ValueType};

    let mut fixture = Fixture::new();
    let wire_source = fixture.object(SOURCE, A, ZoneKind::Battlefield);
    let source_text = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b550", "name":SOURCE,"layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Haunt\nWhen this creature enters or the creature it haunts dies, destroy target enchantment.","power":"2","toughness":"3"}).to_string(),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b551", "name":HAUNTED,"layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"2","toughness":"3"}).to_string(),
    ].join("\n");
    let pack = crate::CardPack::from_json_lines(&source_text).unwrap();
    let cards = [(SOURCE, A), (HAUNTED, B)]
        .map(|(name, owner)| crate::PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner,
            zone: crate::state::ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .to_vec();
    let mut native = crate::MagicEngine::new_puzzle(
        MatchId([56; 16]),
        [56; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    // The battlefield is shared; ownership is established by the puzzle setup.
    let source = crate::game::test_support::object_in(
        &native,
        None,
        crate::state::ZoneKind::Battlefield,
        "00000000-0000-4000-8000-00000000b550",
    );
    let seen = crate::game::test_support::object_in(
        &native,
        None,
        crate::state::ZoneKind::Battlefield,
        "00000000-0000-4000-8000-00000000b551",
    );
    let query = native.rules_query();
    let card = query.card_definition(source).unwrap();
    let definition = query
        .pack
        .abilities(card)
        .into_iter()
        .find(|ability| ability.trigger.is_some() && ability.programs.resolution.is_some())
        .cloned()
        .unwrap();
    let ability = StackAbilityState {
        is_copy: false,
        instance: AbilityInstanceId(1),
        owner: A,
        controller: A,
        kind: StackAbilityKind::Triggered {
            trigger: TriggerId(1),
        },
        definition: definition.id,
        source: ObjectReference::Live(source),
        captured: vec![TypedValue::Object(ObjectReference::Live(seen))],
        program: definition.programs.resolution.unwrap(),
        choices: StackChoices::default(),
        activation_cost: None,
        source_tap_epoch: None,
        source_control_epoch: None,
        payment: PaymentRecord {
            payments: Vec::new(),
        },
        created_by: native.state.next_event,
    };
    let marker = vizier_content_magic::token_copy_program::EXPLICIT_SOURCE;
    let source_reg = Register::new(0, ValueType::Object);
    let seen_reg = Register::new(1, ValueType::Object);
    for parameters in [vec![source_reg, seen_reg], vec![seen_reg, source_reg]] {
        let program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: parameters.clone(),
            captures: vec![marker],
            required_capabilities: std::collections::BTreeSet::new(),
            operations: vec![
                Operation::Capture {
                    capture_tag: marker.tag,
                    value: source_reg,
                },
                Operation::Return,
            ],
        };
        let inputs = crate::game::triggers::stack_parameters(
            query,
            &program,
            &definition,
            &ability,
            &StackChoices::default(),
            None,
        )
        .unwrap();
        for (parameter, input) in parameters.iter().zip(inputs.iter()) {
            let expected = if *parameter == source_reg {
                source
            } else {
                seen
            };
            assert!(
                matches!(input, RuntimeValue::Object(ObjectReference::Live(id)) if *id == expected)
            );
        }
    }
    fixture.paired("source-and-observed-object");

    // The old source, not the card's new hand incarnation, remains the
    // input if it leaves while a trigger is waiting to resolve.
    fixture.cast(BOUNCE, wire_source);
    fixture.resolve();
    crate::game::test_support::move_to_zone(
        &mut native,
        source,
        crate::state::ZoneKind::Hand,
        Some(A),
        crate::state::ObjectRole::ZoneCard,
        900,
    );
    let query = native.rules_query();
    let mut departed = ability.clone();
    query
        .resume_information_reference(&mut departed.source)
        .unwrap();
    assert!(matches!(departed.source, ObjectReference::LastKnown(_)));
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source_reg, seen_reg],
        captures: vec![marker],
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![
            Operation::Capture {
                capture_tag: marker.tag,
                value: source_reg,
            },
            Operation::Return,
        ],
    };
    let inputs = crate::game::triggers::stack_parameters(
        query,
        &program,
        &definition,
        &departed,
        &StackChoices::default(),
        None,
    )
    .unwrap();
    assert!(matches!(&inputs[0], RuntimeValue::Object(reference)
        if query.reference_object(reference).is_some_and(|object| object.id == source)));
    assert!(matches!(&inputs[1], RuntimeValue::Object(ObjectReference::Live(id)) if *id == seen));
    let successor = fixture.object(SOURCE, A, ZoneKind::Hand);
    assert_ne!(wire_source, successor);
    fixture.paired("source-left-before-resolution");
}
