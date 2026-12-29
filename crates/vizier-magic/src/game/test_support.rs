//! Shared game-driving harness for engine tests: one command driver, one
//! battlefield builder and one object lookup, so card tests do not copy them.

#[path = "test_support_semantic.rs"]
mod semantic;
pub(in crate::game) use semantic::{recipient_audit_truth, recipient_truth};
#[path = "test_support_recipient_roots.rs"]
mod recipient_roots;
pub(in crate::game) use recipient_roots::assert_recipient_roots;

use std::sync::OnceLock;
use vizier_content_magic_compiler::{
    CardCompilerInput, CardSource, CatalogCompiler, CompiledCard, OracleGrammarCompiler,
    StructuredAbility,
};
use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId, ObjectId, PlayerId};

use super::{
    CommandRejection, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation, Target,
};
use crate::state::{
    AffectedSetPolicy, ContinuousEffect, ContinuousLayer, DamageState, Duration, EffectKind,
    EffectState, LayerPart, MagicEventKind, ObjectReference, ObjectRole, PermanentState, PhaseKind,
    PowerToughnessLayer, PriorityState, RegionPlacement, RelationEndpoint, RelationKind,
    RelationState, RuleTag, RulesSource, StepKind, TypedValue, ZoneChangeContext,
    ZoneChangeRequest, ZoneKind, propose_zone_changes,
};
use crate::{CardPack, DefinitionId};

pub(in crate::game) const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
pub(in crate::game) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
pub(in crate::game) const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
pub(in crate::game) const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
pub(in crate::game) const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

/// Load the supported playtest source once for this test process.
pub(in crate::game) static SUPPORTED: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/supported-playtest.jsonl"
        ))
        .expect("read supported playtest source")
    });

pub(in crate::game) fn supported_source() -> &'static str {
    SUPPORTED.as_str()
}

/// Share immutable catalog admission; every caller still builds a fresh game.
pub(in crate::game) fn supported_playtest_pack() -> CardPack {
    crate::bench_boards::pack()
}

fn oracle_grammar() -> &'static OracleGrammarCompiler {
    OracleGrammarCompiler::shared().expect("fixture Oracle Grammar")
}

fn oracle_fixture_cards(source: &str, ruleset: &vizier_rules::Ruleset) -> Vec<CompiledCard> {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            oracle_grammar()
                .compile_json_line(line, ruleset)
                .expect("fixture Oracle source")
        })
        .collect()
}

pub(in crate::game) fn oracle_fixture_artifact(source: &str) -> Vec<u8> {
    let ruleset = vizier_content_magic_compiler::default_ruleset().expect("fixture ruleset");
    let cards = oracle_fixture_cards(source, &ruleset);
    fixture_artifact(source, &cards)
}

fn fixture_artifact(source: &str, cards: &[CompiledCard]) -> Vec<u8> {
    let evidence = vizier_content_magic_compiler::draft_evidence(cards).expect("fixture evidence");
    oracle_grammar()
        .compile_cardpack_artifact(source, &evidence)
        .expect("fixture cardpack")
}

pub(in crate::game) fn oracle_fixture_pack(source: &str) -> CardPack {
    CardPack::from_artifact(&oracle_fixture_artifact(source)).expect("admitted fixture cardpack")
}

/// Build the pack from the same sources the game will use. Every card,
/// including a vanilla creature or a keyword with no program, must take
/// the node path before the artifact can serve as a node gameplay test.
pub(in crate::game) fn node_fixture_pack(source: &str) -> CardPack {
    use vizier_content_magic_compiler::oracle_node::CompilePath;
    let ruleset = vizier_content_magic_compiler::default_ruleset().expect("fixture ruleset");
    let cards = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let card = serde_json::from_str(line).expect("fixture source");
            let (path, result) = oracle_grammar().compile_with_path(&card, &ruleset);
            assert_eq!(path, CompilePath::Node, "{line}");
            result.expect("node fixture")
        })
        .collect::<Vec<_>>();
    CardPack::from_artifact(&fixture_artifact(source, &cards)).expect("admitted node cardpack")
}

/// Derive a typed, single-face engine fixture from an admitted Oracle source.
pub(in crate::game) fn structured_fixture_input(
    line: &str,
    edit: impl FnOnce(&mut CardSource, &mut [StructuredAbility]),
) -> CardCompilerInput {
    let mut source: CardSource = serde_json::from_str(line).expect("fixture source");
    assert!(source.card_faces.is_empty());
    let ruleset = vizier_content_magic_compiler::default_ruleset().expect("fixture ruleset");
    let compiled = oracle_grammar()
        .compile(&source, &ruleset)
        .expect("fixture Oracle source");
    let mut abilities = compiled
        .abilities
        .into_iter()
        .filter(|ability| ability.intrinsic)
        .map(|ability| StructuredAbility {
            face_index: ability.face_index,
            ordinal: ability.ordinal,
            ast: ability.ast,
        })
        .collect::<Vec<_>>();
    source.oracle_text = None;
    edit(&mut source, &mut abilities);
    CardCompilerInput::Structured { source, abilities }
}

pub(in crate::game) fn oracle_fixture_overlay(source: &str) -> CardPack {
    static ADMITTED: OnceLock<vizier_content_magic::AdmittedCatalog> = OnceLock::new();
    let base = supported_playtest_pack();
    let admitted = ADMITTED.get_or_init(|| {
        vizier_content_magic::AdmittedCatalog::new(base.catalog(), base.ruleset())
            .expect("fixture base admission")
    });
    let cards = oracle_fixture_cards(source, base.ruleset());
    let source_hash = vizier_content_magic_compiler::card_source_hash(source.as_bytes());
    let execution_hash =
        CatalogCompiler::overlay_canonical_hash(base.canonical_hash(), source_hash);
    let compiled = CatalogCompiler::append_compiled_execution(admitted, cards, execution_hash)
        .expect("fixture catalog overlay");
    CardPack::from_compiled_catalog_extending(
        &base,
        compiled.catalog,
        compiled.ruleset,
        compiled.canonical_hash,
    )
    .expect("admitted fixture catalog overlay")
}

pub(in crate::game) fn empty_board_command(engine: &MagicEngine) -> (PlayerId, MagicCommand) {
    use crate::state::{PriorityState, StepKind};
    let active = engine.active_player().unwrap();
    match engine.active_flow().priority {
        PriorityState::Window { holder, .. } => (holder, MagicCommand::PassPriority),
        PriorityState::Unavailable => match engine.active_flow().turn.step {
            Some(StepKind::DeclareAttackers) => (
                active,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: engine.next_player(active),
                    bands: Vec::new(),
                },
            ),
            Some(StepKind::DeclareBlockers) => (
                engine.next_player(active),
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            ),
            step => panic!("unexpected unavailable priority at {step:?}"),
        },
        PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger"),
    }
}

pub(in crate::game) struct Driver {
    pub(in crate::game) next_command: u64,
    pub(in crate::game) restored: Vec<MagicEngine>,
}

impl Driver {
    pub(in crate::game) fn new() -> Self {
        Self {
            next_command: 1,
            restored: Vec::new(),
        }
    }

    /// Restore the engine from its serialization record and mirror every later
    /// submission into the restored copy, asserting identical outcomes, records
    /// and hashes.
    pub(in crate::game) fn checkpoint(&mut self, engine: &MagicEngine) {
        let restored = MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            engine.serialization_record(),
        )
        .expect("restore complete checkpoint");
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        self.restored.push(restored);
    }

    /// Pass priority as its current holder and return the outcome. A committed
    /// pass consumes its command id; a suspended one keeps it for the answer.
    pub(in crate::game) fn pass_holder(&mut self, engine: &mut MagicEngine) -> MagicOutcome {
        let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
            panic!("priority window is unavailable");
        };
        let outcome = self.submit(engine, holder, MagicCommand::PassPriority, String::new());
        if matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::DecisionAborted
        ) {
            self.next_command += 1;
        }
        outcome
    }

    /// Pass priority until the top stack object resolves; resolution must not
    /// ask the passing player for identities or X.
    pub(in crate::game) fn resolve(&mut self, engine: &mut MagicEngine) {
        let stack = engine.location(ZoneKind::Stack, None);
        let count = engine.objects_in(stack).len();
        assert!(count > 0);
        for _ in 0..4 {
            let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
                panic!("priority window is unavailable during resolution");
            };
            self.commit(engine, holder, MagicCommand::PassPriority);
            if engine.objects_in(stack).len() < count {
                return;
            }
        }
        panic!("one resolution must finish within one priority round");
    }

    pub(in crate::game) fn commit(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        command: MagicCommand,
    ) {
        let command_debug = format!("{command:?}");
        let outcome = self.submit(engine, player, command, command_debug.clone());
        let outcome = pay_with_floating(engine, outcome, |engine, choice| {
            self.submit(engine, player, choice, String::new())
        });
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "{command_debug}: {outcome:?}"
        );
        self.next_command += 1;
    }

    /// Call heads for the coin that the pending resolution flips (rule
    /// 705.2), so that a drawn 1 wins the flip.
    pub(in crate::game) fn call_heads(&mut self, engine: &mut MagicEngine) {
        let call = engine.pending_value_decision().expect("coin call");
        let command = MagicCommand::ChooseValue {
            decision_id: call.id,
            decision_revision: call.expected_revision,
            value: crate::state::DecisionValue::Bool(true),
        };
        // The answer resumes the command whose resolution asked.
        let next = self.next_command;
        self.next_command = engine.pending_command_id().expect("pending command").0;
        self.commit(engine, call.authority, command);
        self.next_command = next;
    }

    pub(in crate::game) fn rejected(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        command: MagicCommand,
        error: CommandRejection,
    ) {
        let command_debug = format!("{command:?}");
        let outcome = self.submit(engine, player, command, command_debug);
        assert_eq!(outcome, MagicOutcome::Rejected(error));
        self.next_command += 1;
    }

    pub(in crate::game) fn cast_target(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        object: ObjectId,
        target: Target,
    ) {
        let command = MagicCommand::CastSpell { object };
        let outcome = self.submit(
            engine,
            player,
            command.clone(),
            format!("{command:?} (target query)"),
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("target decision: {outcome:?}");
        };
        self.commit(
            engine,
            player,
            decision.choose_single(target).expect("legal target"),
        );
    }

    pub(in crate::game) fn pass_window(&mut self, engine: &mut MagicEngine) {
        let PriorityState::Window { ref passed, .. } = engine.active_flow().priority else {
            panic!("priority window is unavailable");
        };
        let remaining = engine.participating_players().len() - passed.len();
        for _ in 0..remaining {
            let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
                panic!("priority window is unavailable");
            };
            self.commit(engine, holder, MagicCommand::PassPriority);
        }
    }

    pub(in crate::game) fn enter_main(&mut self, engine: &mut MagicEngine) {
        while engine.active_flow().turn.phase != PhaseKind::PrecombatMain
            || engine.active_flow().turn.step.is_some()
        {
            self.pass_window(engine);
        }
    }

    pub(in crate::game) fn enter_attack_declaration(&mut self, engine: &mut MagicEngine) {
        assert_eq!(engine.active_flow().turn.phase, PhaseKind::PrecombatMain);
        self.pass_window(engine);
        self.pass_window(engine);
        assert_eq!(
            engine.active_flow().turn.step,
            Some(StepKind::DeclareAttackers)
        );
        assert!(matches!(
            engine.active_flow().priority,
            PriorityState::Unavailable
        ));
    }

    pub(in crate::game) fn finish_turn(&mut self, engine: &mut MagicEngine) {
        let active = engine.active_player().expect("active player");
        while engine.active_player() == Some(active) {
            match engine.active_flow().priority {
                PriorityState::Window { .. } => self.pass_window(engine),
                PriorityState::TriggerPlacement { .. } => {
                    let pending = engine
                        .pending_trigger_order_decision()
                        .expect("trigger order");
                    let command = pending
                        .choose(pending.candidates.clone())
                        .expect("order all triggers");
                    self.commit(engine, pending.player, command);
                }
                PriorityState::Unavailable => match engine.active_flow().turn.step {
                    Some(StepKind::DeclareAttackers) => self.commit(
                        engine,
                        active,
                        MagicCommand::DeclareAttackers {
                            attacker_defenders: Vec::new(),
                            attackers: Vec::new(),
                            defender: engine.next_player(active),
                            bands: Vec::new(),
                        },
                    ),
                    Some(StepKind::DeclareBlockers) => self.commit(
                        engine,
                        engine.next_player(active),
                        MagicCommand::DeclareBlockers { blocks: Vec::new() },
                    ),
                    step => panic!("unexpected unavailable priority at {step:?}"),
                },
            }
        }
    }

    pub(in crate::game) fn meta(&self, engine: &MagicEngine, player: PlayerId) -> MagicCommandMeta {
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: engine
                .in_flight
                .as_ref()
                .filter(|cursor| {
                    matches!(
                        cursor.stage,
                        super::in_flight::InFlightStage::TriggerOrder { .. }
                    )
                })
                .map_or(ClientCommandId(self.next_command), |cursor| {
                    cursor.meta.command_id
                }),
            actor: ActorId(100 + u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::Player,
        }
    }

    pub(in crate::game) fn submit(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        command: MagicCommand,
        _label: String,
    ) -> MagicOutcome {
        let meta = self.meta(engine, player);
        let mirrored = (!self.restored.is_empty()).then(|| command.clone());
        let outcome = engine.submit(meta, command);
        for restored in &mut self.restored {
            let command = mirrored.clone().expect("mirrored command");
            assert_eq!(restored.submit(meta, command), outcome);
            assert_eq!(
                restored.serialization_record(),
                engine.serialization_record()
            );
            assert_eq!(
                restored.state().canonical_hash(),
                engine.state().canonical_hash()
            );
            assert_eq!(restored.batches(), engine.batches());
        }
        outcome
    }
}

pub(in crate::game) fn patterned_deck(
    land: &'static str,
    spell: &'static str,
) -> Vec<&'static str> {
    (0..60)
        .map(|index| if index % 3 == 0 { land } else { spell })
        .collect()
}

pub(in crate::game) fn engine_with_decks(
    match_id: MatchId,
    first: &[&str],
    second: &[&str],
) -> MagicEngine {
    engine_with_card_source(match_id, CARDS, first, second)
}

pub(in crate::game) fn engine_with_card_source(
    match_id: MatchId,
    cards: &str,
    first: &[&str],
    second: &[&str],
) -> MagicEngine {
    engine_with_card_source_and_opening(match_id, cards, first, second, 7)
}

pub(in crate::game) fn engine_with_card_source_and_opening(
    match_id: MatchId,
    cards: &str,
    first: &[&str],
    second: &[&str],
    opening_hand: usize,
) -> MagicEngine {
    let pack = CardPack::from_json_lines(cards).expect("card pack");
    engine_with_cardpack_and_opening(match_id, pack, first, second, opening_hand)
}

pub(in crate::game) fn engine_with_cardpack_and_opening(
    match_id: MatchId,
    pack: CardPack,
    first: &[&str],
    second: &[&str],
    opening_hand: usize,
) -> MagicEngine {
    let compile = |deck: &[&str]| {
        deck.iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("definition"))
            .collect()
    };
    let decks = [
        (PlayerId(1), compile(first)),
        (PlayerId(2), compile(second)),
    ];
    MagicEngine::new_with_opening_hands(match_id, [1; 32], pack, decks, opening_hand).expect("game")
}

pub(in crate::game) fn object_in(
    engine: &MagicEngine,
    player: Option<PlayerId>,
    zone: ZoneKind,
    oracle: &str,
) -> ObjectId {
    let definition = engine.pack.id_for_oracle(oracle).expect("definition");
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .expect("object")
}

pub(in crate::game) fn play_land(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    oracle: &str,
) {
    let land = object_in(engine, Some(player), ZoneKind::Hand, oracle);
    driver.commit(engine, player, MagicCommand::PlayLand { object: land });
}

pub(in crate::game) fn cast_creature(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    oracle: &str,
) -> ObjectId {
    let forest_definition = engine.pack.id_for_oracle(FOREST);
    let forests = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.owner(*object) == Some(player)
                && engine.card_definition(*object) == forest_definition
                && matches!(
                    engine.state.objects().get(*object).map(|state| &state.role),
                    Some(ObjectRole::Permanent(permanent)) if !permanent.tapped
                )
        })
        .take(2)
        .collect::<Vec<_>>();
    assert_eq!(forests.len(), 2);
    for forest in forests {
        driver.commit(
            engine,
            player,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: forest,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
    let creature = object_in(engine, Some(player), ZoneKind::Hand, oracle);
    driver.commit(engine, player, MagicCommand::CastSpell { object: creature });
    driver.pass_window(engine);
    engine
        .creatures()
        .into_iter()
        .find(|object| engine.owner(*object) == Some(player))
        .expect("resolved bear")
}

pub(in crate::game) fn cast_bear(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
) -> ObjectId {
    cast_creature(engine, driver, player, BEARS)
}

pub(in crate::game) fn setup_two_bears(
    match_id: MatchId,
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    ObjectId,
    ObjectId,
) {
    setup_two_creatures(match_id, CARDS, BEARS, BEARS)
}

pub(in crate::game) fn setup_two_creatures(
    match_id: MatchId,
    cards: &str,
    first_oracle: &'static str,
    second_oracle: &'static str,
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    ObjectId,
    ObjectId,
) {
    let (engine, initial, driver, first, second) =
        setup_battlefield(match_id, cards, &[first_oracle], &[second_oracle]);
    (engine, initial, driver, first[0], second[0])
}

pub(in crate::game) fn setup_battlefield(
    match_id: MatchId,
    cards: &str,
    first_creatures: &[&'static str],
    second_creatures: &[&'static str],
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    Vec<ObjectId>,
    Vec<ObjectId>,
) {
    setup_battlefield_with_pack(
        match_id,
        CardPack::from_json_lines(cards).expect("card pack"),
        first_creatures,
        second_creatures,
    )
}

pub(in crate::game) fn setup_battlefield_with_pack(
    match_id: MatchId,
    pack: CardPack,
    first_creatures: &[&'static str],
    second_creatures: &[&'static str],
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    Vec<ObjectId>,
    Vec<ObjectId>,
) {
    stage_battlefield(match_id, pack, first_creatures, second_creatures, None)
}

pub(in crate::game) fn setup_battlefield_with_aura(
    match_id: MatchId,
    cards: &str,
    first_creatures: &[&'static str],
    second_creatures: &[&'static str],
    aura_target: (PlayerId, &'static str),
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    Vec<ObjectId>,
    Vec<ObjectId>,
) {
    stage_battlefield(
        match_id,
        CardPack::from_json_lines(cards).expect("card pack"),
        first_creatures,
        second_creatures,
        Some(aura_target),
    )
}

fn stage_battlefield(
    match_id: MatchId,
    pack: CardPack,
    first_creatures: &[&'static str],
    second_creatures: &[&'static str],
    aura_target: Option<(PlayerId, &'static str)>,
) -> (
    MagicEngine,
    crate::state::MagicState,
    Driver,
    Vec<ObjectId>,
    Vec<ObjectId>,
) {
    let mut first_deck = vec![FOREST, FOREST];
    first_deck.extend_from_slice(first_creatures);
    let mut second_deck = vec![FOREST, FOREST];
    second_deck.extend_from_slice(second_creatures);
    let opening_hand = first_deck.len().max(second_deck.len());
    first_deck.resize(opening_hand, FOREST);
    second_deck.resize(opening_hand, FOREST);
    first_deck.insert(0, FOREST);
    second_deck.insert(0, FOREST);
    let mut engine =
        engine_with_cardpack_and_opening(match_id, pack, &first_deck, &second_deck, opening_hand);
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let timestamp = engine.state.next_timestamp;
    let requests = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .flat_map(|player| {
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .iter()
                .copied()
                .map(move |object| {
                    ZoneChangeRequest::move_to(
                        object,
                        engine.state.root_game,
                        battlefield,
                        RegionPlacement::Top,
                        ObjectRole::Permanent(PermanentState {
                            base_controller: player,
                            controlled_since: timestamp,
                            tapped: false,
                            tap_state_epoch: timestamp,
                            phased_out: false,
                            damage: DamageState {
                                marked: CheckedI64::ZERO,
                                deathtouch_sources: Vec::new(),
                                last_marked_at: None,
                            },
                            battlefield_timestamp: timestamp,
                            last_declared_attacker_turn: None,
                        }),
                    )
                })
        })
        .collect::<Vec<_>>();
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .expect("test battlefield setup");
    let attachment = aura_target.map(|(player, oracle)| {
        let entrant = |owner, oracle| {
            let from = object_in(&engine, Some(owner), ZoneKind::Hand, oracle);
            batch
                .transitions
                .iter()
                .find(|transition| transition.old_object == from)
                .expect("battlefield entry")
                .successors[0]
                .object
                .id
        };
        let aura = entrant(PlayerId(1), first_creatures[0]);
        let target = entrant(player, oracle);
        MagicEventKind::RelationCreated(RelationState {
            id: engine.state.relations().next_ids(1).unwrap()[0],
            game: engine.state.root_game,
            kind: RelationKind::Attachment,
            from: RelationEndpoint::Object(aura),
            to: RelationEndpoint::Object(target),
            source: RulesSource::Object(ObjectReference::Live(aura)),
            created_at: timestamp,
            duration: Duration::WhileSource(ObjectReference::Live(aura)),
        })
    });
    let mut events = vec![MagicEventKind::ZoneChanged(batch)];
    events.extend(attachment);
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id,
            command_id: ClientCommandId(0),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(998)),
        events,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    // These transfers construct the initial position, before scripted turn events.
    // Do not carry their entry observations into that position's rules history.
    let game = engine.state.active_game_id();
    engine.state.instances.get_mut(game).unwrap().rules_history =
        crate::state::RulesHistory::default();
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();
    let creatures_for = |player, oracles: &[&str]| {
        let mut available = engine
            .objects_in(battlefield)
            .iter()
            .copied()
            .filter(|object| engine.owner(*object) == Some(player))
            .collect::<Vec<_>>();
        oracles
            .iter()
            .map(|oracle| {
                let definition = engine.pack.id_for_oracle(oracle).expect("definition");
                let position = available
                    .iter()
                    .position(|object| engine.card_definition(*object) == Some(definition))
                    .expect("test creature");
                available.remove(position)
            })
            .collect::<Vec<_>>()
    };
    let first = creatures_for(PlayerId(1), first_creatures);
    let second = creatures_for(PlayerId(2), second_creatures);
    (engine, initial, Driver::new(), first, second)
}

/// Stages one object into a zone through the production reducer.
#[track_caller]
pub(in crate::game) fn move_to_zone(
    engine: &mut MagicEngine,
    object: ObjectId,
    zone: ZoneKind,
    player: Option<PlayerId>,
    role: ObjectRole,
    command: u64,
) {
    move_batch_to_zone(engine, &[object], zone, player, role, command);
}

/// Settle a cohort of fixture cards in one simultaneous zone change.
pub(in crate::game) fn move_batch_to_zone(
    engine: &mut MagicEngine,
    objects: &[ObjectId],
    zone: ZoneKind,
    player: Option<PlayerId>,
    role: ObjectRole,
    command: u64,
) {
    let requests = objects
        .iter()
        .zip(std::iter::repeat_n(role, objects.len()))
        .map(|(object, role)| {
            ZoneChangeRequest::move_to(
                *object,
                engine.state.root_game,
                engine.location(zone, player),
                RegionPlacement::Top,
                role,
            )
        })
        .collect::<Vec<_>>();
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .expect("zone change");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(999)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(in crate::game) fn declare_attack(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    attacker: ObjectId,
) {
    let active = engine.active_player().expect("active player");
    let defender = engine.next_player(active);
    driver.enter_attack_declaration(engine);
    driver.commit(
        engine,
        active,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender,
            bands: Vec::new(),
        },
    );
    driver.pass_window(engine);
}

pub(in crate::game) fn resolve_unblocked_combat(engine: &mut MagicEngine, driver: &mut Driver) {
    let defender = engine.next_player(engine.active_player().expect("active player"));
    driver.commit(
        engine,
        defender,
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    driver.pass_window(engine);
}

/// The role of an untapped permanent that its controller has had since before
/// this turn.
pub(in crate::game) fn settled_permanent(engine: &MagicEngine, controller: PlayerId) -> ObjectRole {
    let timestamp = engine.state.next_timestamp;
    ObjectRole::Permanent(PermanentState {
        base_controller: controller,
        controlled_since: crate::state::Timestamp(0),
        tapped: false,
        tap_state_epoch: timestamp,
        phased_out: false,
        damage: DamageState {
            marked: CheckedI64::ZERO,
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: timestamp,
        last_declared_attacker_turn: None,
    })
}

/// A position with more cards than the 256 of a puzzle fixture. Player 1 owns
/// every card. The cards start in the library, and each group moves to its zone
/// in one batch. Player 1 has priority in their first main phase. The commands
/// that build the position use numbers from 900,000.
pub(crate) fn crowded_engine(
    match_id: MatchId,
    pack: CardPack,
    groups: &[(DefinitionId, ZoneKind, usize)],
) -> MagicEngine {
    let deck = groups
        .iter()
        .flat_map(|(definition, _, count)| std::iter::repeat_n(*definition, *count))
        .collect();
    let decks = [(PlayerId(1), deck), (PlayerId(2), Vec::new())];
    let mut engine =
        MagicEngine::new_with_opening_hands(match_id, [1; 32], pack, decks, 0).expect("game");
    let mut driver = Driver::new();
    driver.next_command = 900_000;
    driver.enter_main(&mut engine);
    for (command, (definition, zone, count)) in (950_000..).zip(groups) {
        if *count == 0 {
            continue;
        }
        let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
        let cards = engine
            .objects_in(library)
            .iter()
            .copied()
            .filter(|object| engine.card_definition(*object) == Some(*definition))
            .take(*count)
            .collect::<Vec<_>>();
        assert_eq!(cards.len(), *count);
        let (owner, role) = if *zone == ZoneKind::Battlefield {
            (None, settled_permanent(&engine, PlayerId(1)))
        } else {
            (Some(PlayerId(1)), ObjectRole::ZoneCard)
        };
        move_batch_to_zone(&mut engine, &cards, *zone, owner, role, command);
    }
    engine
}

pub(in crate::game) fn change_power(engine: &mut MagicEngine, object: ObjectId, amount: i64) {
    change_power_toughness(engine, object, amount, 0);
}

pub(in crate::game) fn change_power_toughness(
    engine: &mut MagicEngine,
    object: ObjectId,
    power: i64,
    toughness: i64,
) {
    let game = engine.state.root_game;
    let flow = engine.active_flow_id();
    let created_at = engine.state.next_timestamp;
    let controller = engine.controller(object);
    engine
        .state
        .effects_mut()
        .insert_with(|id| EffectState {
            id,
            game,
            flow: Some(flow),
            source: RulesSource::Rule(RuleTag(998)),
            controller,
            created_at,
            duration: Duration::Permanent,
            program: super::query::CORE_SPELL_PROGRAM,
            kind: EffectKind::Continuous(ContinuousEffect {
                affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(object)]),
                duration_conditions: Vec::new(),
                parts: vec![LayerPart {
                    layer: ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify),
                    operation: super::command::PUMP_EFFECT,
                    capture_range: 0..3,
                    timestamp: created_at,
                    depends_on: Vec::new(),
                    reads: Vec::new(),
                    writes: Vec::new(),
                }],
            }),
            captured: vec![
                TypedValue::Object(ObjectReference::Live(object)),
                TypedValue::Integer(CheckedI64::new(power)),
                TypedValue::Integer(CheckedI64::new(toughness)),
            ],
        })
        .expect("effect");
    // This test helper bypasses the event reducer, which normally dirties
    // derived indexes when it applies EffectCreated.
    engine.state.invalidate_characteristic_effect_index();
}

/// Pays a suspended payment with the payer's floating mana, as one payment:
/// the mana a payer choosing one at a time from the first unit that pays
/// something would name. What a test that floats mana and then casts means
/// now that a payment spends floating mana only as chosen. `submit` sends
/// the payment; any other outcome is returned as it is.
pub(in crate::game) fn pay_with_floating(
    engine: &mut MagicEngine,
    mut outcome: MagicOutcome,
    mut submit: impl FnMut(&mut MagicEngine, MagicCommand) -> MagicOutcome,
) -> MagicOutcome {
    while let MagicOutcome::SuspendedPayment(pending) = &outcome {
        let Some(command) = floating_step(engine, pending) else {
            return outcome;
        };
        let next = submit(engine, command);
        if next == outcome {
            return next;
        }
        outcome = next;
    }
    outcome
}

/// The payment [`pay_with_floating`] makes: one mana at a time of the first
/// floating unit that pays something while anything is owed, sent whole;
/// `None` when something is owed and no floating mana pays it.
pub(in crate::game) fn floating_step(
    engine: &MagicEngine,
    pending: &crate::PendingManaPaymentDecision,
) -> Option<MagicCommand> {
    let mut staged = engine.clone();
    let mut floating = Vec::new();
    while staged
        .project(pending.player)
        .payment
        .is_some_and(|payment| !payment.remaining.is_empty())
    {
        let unit = *staged.choosable_floating().first()?;
        staged
            .stage_payment(super::PaymentPart::Floating(unit))
            .ok()?;
        floating.push(unit);
    }
    Some(MagicCommand::ChoosePayment {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        choice: super::ManaPaymentChoice::Pay(super::PaymentSelection {
            floating,
            ..super::PaymentSelection::default()
        }),
    })
}

/// Stages one part of the payment in flight, as a payment does before it
/// commits, and returns the prompt as it then stands: how a test looks at a
/// payment one part at a time. A payer names the parts in one payment.
pub(in crate::game) fn stage(
    engine: &mut MagicEngine,
    part: &super::PaymentPart,
) -> crate::PendingManaPaymentDecision {
    assert!(
        engine.stage_payment(part.clone()).is_ok(),
        "the payment takes {part:?}"
    );
    engine.pending_payment().expect("payment in flight")
}

/// The payment that commits what is staged: nothing more.
pub(in crate::game) fn commit_staged() -> super::ManaPaymentChoice {
    super::ManaPaymentChoice::Pay(super::PaymentSelection::default())
}

/// [`pay_with_floating`] for a test that submits with its own metadata: each
/// payment choice resumes the command in flight.
pub(in crate::game) fn paid(engine: &mut MagicEngine, outcome: MagicOutcome) -> MagicOutcome {
    pay_with_floating(engine, outcome, |engine, command| {
        let meta = engine.in_flight.as_ref().expect("payment in flight").meta;
        engine.submit(meta, command)
    })
}

/// An action on its way to a live engine: a command, or a part of a payment,
/// which a payer names in their whole payment and a test stages to look at
/// the payment one part at a time.
#[expect(
    clippy::large_enum_variant,
    reason = "a test holds one action at a time"
)]
pub(in crate::game) enum Dispatch {
    Command(MagicCommandMeta, MagicCommand),
    Part(super::PaymentPart),
}

/// [`crate::SimulationRoot::prepare_dispatch`], with a part of a payment
/// bound as the part it is.
pub(in crate::game) fn dispatch(
    root: &crate::SimulationRoot,
    engine: &MagicEngine,
    action: &crate::SimulationAction,
    identity: (vizier_core::ActorId, vizier_core::ClientCommandId),
) -> Dispatch {
    let part = |selection: crate::SimulationPaymentSelection| crate::SimulationAction {
        player: action.player,
        kind: crate::SimulationActionKind::Pay(selection),
    };
    let wrapped = match action.kind {
        crate::SimulationActionKind::PaySource {
            source,
            ordinal,
            mana,
            counters_removed,
            sacrifice,
            ..
        } => Some(part(crate::SimulationPaymentSelection {
            sources: vec![crate::SimulationManaActivation {
                source,
                ordinal,
                mana,
                counters_removed,
                sacrifice,
            }],
            ..crate::SimulationPaymentSelection::default()
        })),
        crate::SimulationActionKind::PaySpecial(effect) => {
            Some(part(crate::SimulationPaymentSelection {
                special_sources: vec![effect],
                ..crate::SimulationPaymentSelection::default()
            }))
        }
        crate::SimulationActionKind::SpendFloating(unit) => {
            Some(part(crate::SimulationPaymentSelection {
                floating: vec![unit],
                ..crate::SimulationPaymentSelection::default()
            }))
        }
        crate::SimulationActionKind::SacrificeForPayment(handle) => {
            Some(part(crate::SimulationPaymentSelection {
                sacrifices: vec![handle],
                ..crate::SimulationPaymentSelection::default()
            }))
        }
        crate::SimulationActionKind::RemoveCounterForPayment(offer) => {
            Some(part(crate::SimulationPaymentSelection {
                counters: vec![offer],
                ..crate::SimulationPaymentSelection::default()
            }))
        }
        _ => None,
    };
    let (meta, command) = root
        .prepare_dispatch(engine, wrapped.as_ref().unwrap_or(action), identity)
        .expect("dispatch");
    match (wrapped, command) {
        (
            Some(_),
            MagicCommand::ChoosePayment {
                choice: super::ManaPaymentChoice::Pay(selection),
                ..
            },
        ) => Dispatch::Part(
            selection
                .sources
                .first()
                .map(|source| super::PaymentPart::Source(*source))
                .or_else(|| {
                    selection
                        .floating
                        .first()
                        .map(|unit| super::PaymentPart::Floating(*unit))
                })
                .or_else(|| {
                    selection
                        .sacrifices
                        .first()
                        .map(|object| super::PaymentPart::Sacrifice(*object))
                })
                .expect("one part"),
        ),
        (_, command) => Dispatch::Command(meta, command),
    }
}

impl MagicEngine {
    /// Submits `dispatched`, staging a part of a payment.
    pub(in crate::game) fn submit_dispatch(&mut self, dispatched: Dispatch) -> MagicOutcome {
        match dispatched {
            Dispatch::Command(meta, command) => self.submit(meta, command),
            Dispatch::Part(part) => {
                assert!(
                    self.stage_payment(part.clone()).is_ok(),
                    "the payment takes {part:?}"
                );
                MagicOutcome::SuspendedPayment(self.pending_payment().expect("payment"))
            }
        }
    }
}
