//! A match that loads only its own cards plays as it does with the whole pack.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use vizier_content_magic::content_parts::{
    FragmentInput, MatchParts, PartsError, ProducedRelease, ReleaseRoot, ShardInput,
    load_match_content, load_pack, produce_release, write_release_directory,
};
use vizier_content_magic::{CardDefId, LoadedCardPack, RulesTextCache};
use vizier_core::{Hash256, MatchId, ObjectId, PlayerId};

use super::test_support::{Driver, floating_step, object_in};
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::{DecisionValue, PriorityState, StateContentError, ZoneKind};
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome, MagicView,
    ManaAbilityActivation, PendingCardNameDecision, PuzzleCard, PuzzleSetup, SemanticLocation,
    SemanticRegionHandle, SetupError, Target, ViewerProjection, VisibleRulesTextBlock,
    VisibleTextRecipe,
};

/// A double-faced card, a token maker, a modal spell and a spell that names a
/// card.
const MESSENGER: &str = "f6634a84-a9ce-4bbd-bc2c-3f9179b7f16a";
const ALARM: &str = "5b2364d7-a811-4595-a1b4-224c70555ffa";
const SALVE: &str = "8da8644c-75a1-4fe9-8e94-900d948d631c";
const CONSULTATION: &str = "9a1412db-45ad-46ea-8f12-a85d203113d8";
/// A name of the release that no card of this match has.
const ABSENT_NAME: &str = "Plague Rats";

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const OPENING_HAND: usize = 7;

struct Release {
    pack: LoadedCardPack,
    parts: ProducedRelease,
}

fn release() -> &'static Release {
    static RELEASE: OnceLock<Release> = OnceLock::new();
    RELEASE.get_or_init(|| {
        let pack = load_pack(&vizier_content_magic::content_parts::supported_playtest_pack())
            .expect("supported pack");
        let parts = produce_release(&pack).expect("release parts");
        Release { pack, parts }
    })
}

fn definition(oracle: &str) -> CardDefId {
    release()
        .pack
        .catalog
        .id_for_oracle(oracle)
        .expect("released card")
}

fn named(name: &str) -> CardDefId {
    release()
        .pack
        .catalog
        .id_for_name(name)
        .unwrap_or_else(|| panic!("released card {name}"))
}

/// Ten basic lands in the library, then the opening hand.
fn decks() -> [(PlayerId, Vec<CardDefId>); 2] {
    let mountain = named("Mountain");
    let mut first = vec![mountain; 10];
    first.extend([
        mountain,
        definition(MESSENGER),
        named("Plains"),
        definition(ALARM),
        named("Swamp"),
        definition(CONSULTATION),
        definition(SALVE),
    ]);
    [(P1, first), (P2, vec![mountain; 17])]
}

fn roots() -> BTreeSet<CardDefId> {
    decks().into_iter().flat_map(|(_, deck)| deck).collect()
}

fn oracle(id: CardDefId) -> &'static str {
    &release()
        .pack
        .catalog
        .card(id)
        .expect("released card")
        .oracle_id
}

fn prefix(id: CardDefId) -> u8 {
    u8::from_str_radix(&oracle(id)[..2], 16).expect("Oracle prefix")
}

/// Loads `roots` with the fragments of `sent`.
fn load(
    root: ReleaseRoot,
    roots: &BTreeSet<CardDefId>,
    sent: &BTreeSet<CardDefId>,
) -> Result<CardPack, PartsError> {
    let parts = &release().parts;
    let prefixes: BTreeSet<u8> = sent.iter().map(|&id| prefix(id)).collect();
    let shards: Vec<_> = prefixes
        .iter()
        .map(|&prefix| ShardInput {
            prefix,
            bytes: &parts.shards[usize::from(prefix)],
        })
        .collect();
    let fragments: Vec<_> = sent
        .iter()
        .map(|&id| FragmentInput {
            oracle_id: oracle(id),
            bytes: &parts.fragments[&id],
        })
        .collect();
    let content = load_match_content(MatchParts {
        release: root,
        descriptor: &parts.descriptor,
        core: &parts.core,
        roots,
        shards: &shards,
        fragments: &fragments,
    })?;
    Ok(CardPack::from_parts(content).expect("admitted match pack"))
}

fn match_pack(roots: &BTreeSet<CardDefId>) -> CardPack {
    load(release().parts.root, roots, roots).expect("match content")
}

fn engine(pack: CardPack) -> Result<MagicEngine, SetupError> {
    MagicEngine::new_with_opening_hands(
        MatchId(*b"content-parts-01"),
        [7; 32],
        pack,
        decks(),
        OPENING_HAND,
    )
}

fn card_name(id: CardDefId) -> &'static str {
    let catalog = &release().pack.catalog;
    let name = catalog.card(id).expect("released card").name;
    &catalog
        .registries
        .card_names
        .get(name)
        .expect("released name")
        .external_id
}

/// The same game on the whole pack and on the match pack.
struct Pair {
    whole: MagicEngine,
    parts: MagicEngine,
    driver: Driver,
    /// The script's current step, for a failure message.
    step: String,
    /// The object that the next spell with a target takes.
    target: Option<ObjectId>,
}

impl Pair {
    fn new() -> Self {
        let whole = super::test_support::supported_playtest_pack();
        let pair = Self {
            whole: engine(whole).expect("whole game"),
            parts: engine(match_pack(&roots())).expect("match game"),
            driver: Driver::new(),
            step: "reach the first main phase".to_owned(),
            target: None,
        };
        pair.assert_equal("setup");
        pair
    }

    /// Everything but the content identity of the header must be equal.
    fn assert_equal(&self, step: &str) {
        let mut normalized = self.parts.state().clone();
        assert_ne!(
            normalized.header.cardpack_hash,
            self.whole.state().header.cardpack_hash
        );
        normalized.header.cardpack_hash = self.whole.state().header.cardpack_hash;
        assert_eq!(
            normalized.canonical_hash(),
            self.whole.state().canonical_hash(),
            "state after {step}"
        );
        assert_eq!(self.whole.batches().len(), self.parts.batches().len());
        if let (Some(whole), Some(parts)) =
            (self.whole.batches().last(), self.parts.batches().last())
        {
            assert_eq!(whole.events, parts.events, "events after {step}");
            assert_eq!(whole.event_chain_hash, parts.event_chain_hash);
        }
        for player in [P1, P2] {
            assert_eq!(
                self.whole.project(player),
                self.parts.project(player),
                "view and actions of {player:?} after {step}"
            );
        }
    }

    /// Submits one command to both games.
    fn submit(&mut self, player: PlayerId, command: MagicCommand) -> MagicOutcome {
        let step = format!("{command:?}");
        let mut meta = self.driver.meta(&self.whole, player);
        // An answer continues the command that asked, also one that committed.
        if let Some(command_id) = self.whole.pending_command_id() {
            meta.command_id = command_id;
        }
        let whole = self.whole.submit(meta, command.clone());
        let mut parts = self.parts.submit(meta, command);
        if let (MagicOutcome::Committed(whole), MagicOutcome::Committed(parts)) =
            (&whole, &mut parts)
        {
            parts.state_hash = whole.state_hash;
        }
        assert_eq!(whole, parts, "outcome of {step}");
        self.assert_equal(&step);
        whole
    }

    /// Where the game stands and each decision that it waits for.
    fn waiting(&self) -> String {
        let game = &self.whole;
        let flow = game.active_flow();
        format!(
            "step `{}`; turn {:?} of {:?}, {:?} {:?}, priority {:?}; command {:?}, value {:?}, \
             modes {:?}, targets {:?}, payment {:?}, object {:?}, object group {:?}, \
             replacement {:?}, trigger order {:?}, variables {:?}",
            self.step,
            flow.turn.turn,
            game.active_player(),
            flow.turn.phase,
            flow.turn.step,
            flow.priority,
            game.pending_command_id(),
            game.pending_value_decision(),
            game.pending_mode_decision(),
            game.pending_target_decision(),
            game.pending_payment(),
            game.pending_object_choice_decision(),
            game.pending_object_group_decision(),
            game.pending_replacement_decision(),
            game.pending_trigger_order_decision(),
            game.pending_variable_decision(),
        )
    }

    /// A choice that opens while a spell resolves can follow a commit, so the
    /// outcome does not say that the command ended.
    fn open_decision(&self) -> Option<MagicOutcome> {
        let game = &self.whole;
        game.pending_value_decision()
            .map(MagicOutcome::SuspendedValueChoice)
            .or_else(|| {
                game.pending_mode_decision()
                    .map(MagicOutcome::SuspendedModes)
            })
            .or_else(|| game.pending_target_decision().map(MagicOutcome::Suspended))
            .or_else(|| game.pending_payment().map(MagicOutcome::SuspendedPayment))
    }

    /// Sends a command and answers each decision that it asks for, until the
    /// game waits for none.
    fn play(&mut self, player: PlayerId, command: MagicCommand) {
        let sent = format!("{command:?} by {player:?}");
        let mut outcome = self.submit(player, command);
        for _ in 0..16 {
            if matches!(outcome, MagicOutcome::Committed(_)) {
                if let Some(decision) = self.open_decision() {
                    outcome = decision;
                } else {
                    assert!(
                        self.whole.pending_command_id().is_none(),
                        "{sent} leaves a decision that the script does not answer: {}",
                        self.waiting()
                    );
                    self.driver.next_command += 1;
                    return;
                }
            }
            let (actor, answer) = match &outcome {
                MagicOutcome::SuspendedPayment(pending) => (
                    pending.player,
                    floating_step(&self.whole, pending).expect("floating mana pays"),
                ),
                MagicOutcome::SuspendedModes(pending) => (
                    pending.player,
                    pending.choose_one(pending.modes[0]).expect("first mode"),
                ),
                MagicOutcome::Suspended(pending) => (
                    pending.player,
                    pending
                        .choose_single(self.target.map_or(Target::Player(P1), Target::Object))
                        .expect("the script's target"),
                ),
                MagicOutcome::SuspendedValueChoice(pending) => {
                    let name = self
                        .whole
                        .card_pack()
                        .catalog()
                        .registries
                        .card_names
                        .id_for(ABSENT_NAME)
                        .expect("released name");
                    assert!(pending.candidates.contains(&DecisionValue::CardName(name)));
                    let decision = PendingCardNameDecision::from_value_choice(pending)
                        .expect("card name choice");
                    (pending.player, decision.choose(name).expect("offered name"))
                }
                other => panic!(
                    "unexpected outcome of {sent}: {other:?}; {}",
                    self.waiting()
                ),
            };
            outcome = self.submit(actor, answer);
        }
        panic!("the decisions of {sent} must end: {}", self.waiting());
    }

    /// Takes the one action that the game waits for when nobody casts.
    fn advance(&mut self) {
        match self.whole.active_flow().priority {
            PriorityState::Window { holder, .. } => {
                self.play(holder, MagicCommand::PassPriority);
            }
            PriorityState::Unavailable => {
                let active = self.whole.active_player().expect("active player");
                let step = self.whole.active_flow().turn.step;
                let defender = self.whole.next_player(active);
                if step == Some(crate::state::StepKind::DeclareAttackers) {
                    self.play(
                        active,
                        MagicCommand::DeclareAttackers {
                            attacker_defenders: Vec::new(),
                            attackers: Vec::new(),
                            defender,
                            bands: Vec::new(),
                        },
                    );
                } else {
                    assert_eq!(step, Some(crate::state::StepKind::DeclareBlockers));
                    self.play(
                        defender,
                        MagicCommand::DeclareBlockers { blocks: Vec::new() },
                    );
                }
            }
            PriorityState::TriggerPlacement { .. } => {
                panic!("unexpected trigger order: {}", self.waiting())
            }
        }
    }

    fn count(&self, zone: ZoneKind, player: Option<PlayerId>) -> usize {
        self.whole
            .objects_in(self.whole.location(zone, player))
            .len()
    }

    /// Passes to the first main phase of the next turn of `player`.
    fn next_main(&mut self, player: PlayerId) {
        self.step = format!("pass to the next main phase of {player:?}");
        let start = self.whole.active_flow().turn.turn;
        for _ in 0..200 {
            let turn = &self.whole.active_flow().turn;
            if turn.turn != start
                && self.whole.active_player() == Some(player)
                && turn.phase == crate::state::PhaseKind::PrecombatMain
                && self.count(ZoneKind::Stack, None) == 0
            {
                return;
            }
            self.advance();
        }
        panic!("the next turn of {player:?} must come: {}", self.waiting());
    }

    fn resolve_stack(&mut self) {
        for _ in 0..16 {
            if self.count(ZoneKind::Stack, None) == 0 {
                return;
            }
            self.advance();
        }
        panic!("the stack must empty: {}", self.waiting());
    }

    fn land(&mut self, player: PlayerId, name: &str) {
        self.step = format!("{player:?} plays {name}");
        let object = object_in(
            &self.whole,
            Some(player),
            ZoneKind::Hand,
            oracle(named(name)),
        );
        self.play(player, MagicCommand::PlayLand { object });
    }

    fn tap(&mut self, name: &str) {
        self.step = format!("tap {name}");
        // Both players have Mountains, so take the one of the first player.
        let definition = Some(named(name));
        let source = self
            .whole
            .objects_in(self.whole.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|&object| {
                self.whole.card_definition(object) == definition
                    && self.whole.owner(object) == Some(P1)
            })
            .expect("land of the first player");
        self.play(
            P1,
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
    }

    fn cast(&mut self, card: &str) {
        let name = release().pack.catalog.id_for_oracle(card).map(card_name);
        self.step = format!("cast and resolve {}", name.unwrap_or(card));
        let object = object_in(&self.whole, Some(P1), ZoneKind::Hand, card);
        self.play(P1, MagicCommand::CastSpell { object });
        self.resolve_stack();
    }

    fn face_index(&self, object: ObjectId) -> usize {
        let face = self
            .whole
            .state()
            .objects()
            .get(object)
            .and_then(|state| state.representation.card_like())
            .expect("card object")
            .face
            .face;
        release()
            .pack
            .catalog
            .card(definition(MESSENGER))
            .expect("released card")
            .faces
            .iter()
            .position(|&printed| printed == face)
            .expect("face of the card")
    }
}

#[test]
fn a_match_pack_plays_like_the_whole_pack() {
    let mut pair = Pair::new();
    for _ in 0..8 {
        if pair.whole.active_flow().turn.phase == crate::state::PhaseKind::PrecombatMain {
            break;
        }
        pair.advance();
    }

    pair.land(P1, "Mountain");
    pair.tap("Mountain");
    pair.cast(MESSENGER);
    let messenger = object_in(&pair.whole, None, ZoneKind::Battlefield, MESSENGER);
    assert_eq!(pair.face_index(messenger), 0);

    pair.next_main(P2);
    pair.land(P2, "Mountain");

    // No spell was cast in the turn before, so the card transforms.
    pair.next_main(P1);
    assert_eq!(pair.face_index(messenger), 1);
    pair.land(P1, "Plains");
    pair.tap("Mountain");
    pair.tap("Plains");
    let permanents = pair.count(ZoneKind::Battlefield, None);
    pair.cast(ALARM);
    assert_eq!(pair.count(ZoneKind::Battlefield, None), permanents + 2);

    pair.next_main(P2);
    pair.land(P2, "Mountain");

    pair.next_main(P1);
    pair.land(P1, "Swamp");
    pair.tap("Plains");
    pair.cast(SALVE);
    assert_eq!(
        pair.whole.state().root_instance().players[&P1].life.get(),
        23
    );
    pair.tap("Swamp");
    pair.cast(CONSULTATION);
    assert_eq!(pair.count(ZoneKind::Library, Some(P1)), 0);

    // Two spells were cast in the turn before, so the card transforms back.
    pair.next_main(P2);
    assert_eq!(pair.face_index(messenger), 0);

    // The match pack restores its own game and no other pack does.
    let record = pair.parts.serialization_record();
    let restored =
        MagicEngine::from_serialization_record(pair.parts.card_pack().clone(), record.clone())
            .expect("restore with the match pack");
    assert_eq!(restored.state(), pair.parts.state());
    assert!(
        MagicEngine::from_serialization_record(pair.whole.card_pack().clone(), record).is_err()
    );
}

#[test]
fn a_match_pack_has_the_identity_of_its_release_and_cards() {
    let pack = match_pack(&roots());
    let (root, closure) = pack.match_content().expect("match identity");
    assert_eq!(root, release().parts.root);
    assert_eq!(pack.canonical_hash(), closure.0);
    let mut more = roots();
    more.insert(named("Lightning Bolt"));
    let other = match_pack(&more);
    assert_ne!(other.canonical_hash(), pack.canonical_hash());
    assert!(
        super::test_support::supported_playtest_pack()
            .match_content()
            .is_none()
    );
    let game = engine(pack).expect("match game");
    assert_eq!(
        crate::state::validate_pinned_content(game.state(), &other),
        Err(StateContentError::HeaderMismatch)
    );
}

#[test]
fn a_card_outside_the_match_is_refused() {
    let mut fewer = roots();
    fewer.remove(&definition(SALVE));
    assert!(matches!(
        engine(match_pack(&fewer)),
        Err(SetupError::UnknownDefinition)
    ));
    let pack = match_pack(&fewer);
    assert!(pack.get(definition(SALVE)).is_none());
    assert!(pack.id_for_oracle(SALVE).is_none());
}

#[test]
fn a_missing_or_extra_fragment_or_a_wrong_root_is_refused() {
    let declared = roots();
    let root = release().parts.root;
    let mut fewer = declared.clone();
    fewer.remove(&definition(SALVE));
    assert_eq!(
        load(root, &declared, &fewer).map(|_| ()),
        Err(PartsError::InventoryMismatch)
    );
    let mut more = declared.clone();
    more.insert(named("Lightning Bolt"));
    assert_eq!(
        load(root, &declared, &more).map(|_| ()),
        Err(PartsError::InventoryMismatch)
    );
    let mut wrong = root.0.0;
    wrong[0] ^= 1;
    assert_eq!(
        load(ReleaseRoot(Hash256(wrong)), &declared, &declared).map(|_| ()),
        Err(PartsError::HashMismatch)
    );
}

/// The loader reads the vertical slice from its artifact and from a release
/// directory of the same rows.
#[test]
fn a_path_loads_the_same_pack_from_either_form() {
    const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
    const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

    let slice =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/cardpacks/vertical-slice.vzc");
    let directory = std::env::temp_dir().join(format!("vizier-pack-load-{}", std::process::id()));
    let linked = load_pack(&slice).expect("vertical slice");
    let parts = produce_release(&linked).expect("release parts");
    write_release_directory(&parts, &directory).expect("release directory");

    let whole =
        CardPack::from_artifact(&std::fs::read(&slice).expect("fixture")).expect("whole pack");
    for path in [&slice, &directory] {
        let loaded = CardPack::load(path, None).expect("every card");
        assert!(loaded == whole, "the pack of {}", path.display());
    }

    let [from_artifact, from_directory] = [&slice, &directory]
        .map(|path| CardPack::load(path, Some(&[MOUNTAIN, BOLT])).expect("named cards"));
    assert_eq!(from_artifact.catalog(), from_directory.catalog());
    let mountain = from_artifact.id_for_oracle(MOUNTAIN).expect("Mountain");
    let mut first = vec![mountain; 11];
    first.extend([from_artifact.id_for_oracle(BOLT).expect("Bolt"); 6]);
    let decks = [(P1, first), (P2, vec![mountain; 17])];
    let [whole, parts] = [from_artifact, from_directory].map(|pack| {
        MagicEngine::new_with_opening_hands(
            MatchId(*b"content-parts-02"),
            [7; 32],
            pack,
            decks.clone(),
            OPENING_HAND,
        )
        .expect("game")
    });
    let mut pair = Pair {
        whole,
        parts,
        driver: Driver::new(),
        step: "reach the first main phase".to_owned(),
        target: None,
    };
    pair.assert_equal("setup");
    for _ in 0..8 {
        if pair.whole.active_flow().turn.phase == crate::state::PhaseKind::PrecombatMain {
            break;
        }
        pair.advance();
    }
    let land = object_in(&pair.whole, Some(P1), ZoneKind::Hand, MOUNTAIN);
    pair.play(P1, MagicCommand::PlayLand { object: land });
    let source = object_in(&pair.whole, None, ZoneKind::Battlefield, MOUNTAIN);
    pair.play(
        P1,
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
    let object = object_in(&pair.whole, Some(P1), ZoneKind::Hand, BOLT);
    pair.play(P1, MagicCommand::CastSpell { object });
    pair.resolve_stack();
    assert_eq!(
        pair.whole.state().root_instance().players[&P1].life.get(),
        17
    );
    std::fs::remove_dir_all(&directory).expect("remove the directory");
}

/// One object of a view, the recipe of its text and the formatted blocks.
type FormattedText = (u64, VisibleTextRecipe, Vec<VisibleRulesTextBlock>, bool);

/// The view of one player and the text that a client formats from it.
fn presented(game: &MagicEngine, player: PlayerId) -> (MagicView, Vec<FormattedText>) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: player,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .expect("cursor");
    let mut projection = ViewerProjection::for_player_view(player, 1);
    let view = game
        .player_view(&mut projection, cursor, |owner, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(owner.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("player view");
    let pack = game.card_pack();
    let mut cache = RulesTextCache::default();
    let texts = view
        .text_recipes()
        .iter()
        .map(|(handle, recipe)| {
            let (blocks, complete) =
                recipe.render_with(pack.catalog(), pack.canonical_hash(), &mut cache);
            (*handle, recipe.clone(), blocks, complete)
        })
        .collect();
    (view.view().clone(), texts)
}

const ANGEL: &str = "Serra Angel";
/// Elspeth, Sun's Champion.
const ELSPETH: &str = "05e6b243-48a6-4a42-bc5f-413441de9c33";

/// A token has no face row, so its text must not depend on the faces that a
/// match loads (rule 111.1).
#[test]
fn a_match_pack_shows_tokens_and_emblems_like_the_whole_pack() {
    let battlefield = [
        "Island", "Island", "Island", "Island", "Island", "Island", "Island", "Island", "Island",
        "Plains", "Plains", "Plains", "Plains", "Plains", "Plains", "Plains", "Plains", "Plains",
        ANGEL,
    ];
    let hand = [
        "Raise the Alarm",
        "Norn's Inquisitor",
        "Cackling Counterpart",
    ];
    let card = |name: &str, zone| PuzzleCard {
        definition: named(name),
        owner: P1,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards: Vec<_> = battlefield
        .iter()
        .map(|name| card(name, ZoneKind::Battlefield))
        .chain([PuzzleCard {
            definition: definition(ELSPETH),
            ..card("Island", ZoneKind::Hand)
        }])
        .chain(hand.iter().map(|name| card(name, ZoneKind::Hand)))
        .chain((0..8).map(|_| card("Island", ZoneKind::Library)))
        .chain((0..8).map(|_| PuzzleCard {
            owner: P2,
            ..card("Island", ZoneKind::Library)
        }))
        .collect();
    let roots: BTreeSet<_> = cards.iter().map(|card| card.definition).collect();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let [whole, parts] = [
        super::test_support::supported_playtest_pack(),
        match_pack(&roots),
    ]
    .map(|pack| {
        MagicEngine::new_puzzle(MatchId(*b"content-parts-03"), [7; 32], pack, &setup)
            .expect("puzzle")
    });
    let mut pair = Pair {
        whole,
        parts,
        driver: Driver::new(),
        step: "set up".to_owned(),
        target: None,
    };
    let compare = |pair: &Pair| {
        for player in [P1, P2] {
            assert_eq!(
                presented(&pair.whole, player),
                presented(&pair.parts, player),
                "player view of {player:?} after {}",
                pair.step
            );
        }
    };
    let tokens = |pair: &Pair| -> Vec<ObjectId> {
        pair.whole
            .objects_in(pair.whole.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|&object| pair.whole.card_definition(object).is_none())
            .collect()
    };
    compare(&pair);

    tap_all(&mut pair, "Island");
    tap_all(&mut pair, "Plains");
    pair.cast(oracle(named("Raise the Alarm")));
    assert_eq!(tokens(&pair).len(), 2);
    compare(&pair);
    pair.target = Some(object_in(
        &pair.whole,
        None,
        ZoneKind::Battlefield,
        oracle(named(ANGEL)),
    ));
    pair.cast(oracle(named("Cackling Counterpart")));
    pair.target = None;
    assert_eq!(tokens(&pair).len(), 3, "a copy of a card");
    compare(&pair);
    pair.cast(oracle(named("Norn's Inquisitor")));
    let incubator = *tokens(&pair).last().expect("Incubator");
    assert_eq!(tokens(&pair).len(), 4);
    compare(&pair);
    // Each rule that asks for a name reads it here.
    for token in tokens(&pair) {
        let reference = crate::state::ObjectReference::Live(token);
        let [whole, parts] =
            [&pair.whole, &pair.parts].map(|game| game.rules_query().object_card_names(&reference));
        assert!(whole.is_some(), "a token has a name");
        assert_eq!(whole, parts, "the names of a token");
    }
    pair.step = "transform the Incubator".to_owned();
    pair.play(
        P1,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: incubator,
                ability_ordinal: 0,
            },
        },
    );
    // The ability of a token is on the stack.
    compare(&pair);
    pair.resolve_stack();
    compare(&pair);
    assert!(
        tokens(&pair).iter().any(|&token| pair
            .whole
            .state()
            .objects()
            .get(token)
            .and_then(|state| state.representation.card_like())
            .is_some_and(|card| card.face.face.index() == 1)),
        "a token with its back face up"
    );
    pair.cast(ELSPETH);
    let elspeth = object_in(&pair.whole, None, ZoneKind::Battlefield, ELSPETH);
    // Three turns of loyalty pay for the emblem.
    for ordinal in [0, 0, 0, 2] {
        pair.step = "activate a loyalty ability".to_owned();
        pair.play(
            P1,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: elspeth,
                    ability_ordinal: ordinal,
                },
            },
        );
        compare(&pair);
        pair.resolve_stack();
        compare(&pair);
        if ordinal == 0 {
            pair.next_main(P1);
        }
    }
    assert!(
        !pair
            .whole
            .objects_in(pair.whole.location(ZoneKind::Command, None))
            .is_empty(),
        "an emblem in the command zone"
    );
}

/// Taps each land of the first player that has that name.
fn tap_all(pair: &mut Pair, name: &str) {
    pair.step = format!("tap each {name}");
    let definition = Some(named(name));
    let sources: Vec<_> = pair
        .whole
        .objects_in(pair.whole.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|&object| pair.whole.card_definition(object) == definition)
        .collect();
    for source in sources {
        pair.play(
            P1,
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
    }
}

/// A match pack can hold one card with a rule of a declaration, and no other
/// card that states it. The card alone must switch on the checks.
#[test]
fn a_card_alone_switches_on_the_declaration_rules_that_it_states() {
    let pack = |type_line: &str, text: &str| {
        let row = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000c001","name":"Lone Rule","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"{type_line}","power":"2","toughness":"2","oracle_text":"{text}"}}"#
        );
        CardPack::from_json_lines(&row).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    };
    let alone = pack(
        "Creature — Jackal",
        "Lone Rule can't attack or block alone.",
    );
    assert!(alone.has_attack_requirements() && alone.has_forced_blocking());
    let walls = pack(
        "Creature — Cleric",
        "All Walls able to block Lone Rule do so.",
    );
    assert!(walls.has_forced_blocking());
    let gift = pack(
        "Enchantment — Aura",
        r"Enchant creature\nAll creatures able to block enchanted creature do so.",
    );
    assert!(gift.has_forced_blocking());
}

/// A card that cloaks has the ward of its own mechanic. A match pack with no
/// disguise card must still give the face-down permanent its characteristics
/// (rule 701.58a).
#[test]
fn a_card_that_cloaks_alone_can_put_a_card_face_down() {
    // The release names both ward mechanics.
    let cloaks = match_pack(&BTreeSet::from([named("Vannifar, Evolved Enigma")]));
    assert!(
        super::command::characteristic_rules(&cloaks)
            .supports_face_down(super::cloak::CLOAK_FACE_DOWN)
    );
}

/// A match pack can hold a card that offers to reveal the first draw and no
/// card with miracle. The draw of the turn still asks its player.
#[test]
fn a_card_alone_asks_to_reveal_the_draw_of_the_turn() {
    let rows = [
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c002","name":"Lone Reveal","layout":"normal","mana_cost":"{U}","type_line":"Enchantment","oracle_text":"You may reveal the first card you draw each turn as you draw it. Whenever you reveal an instant or sorcery card this way, you gain 1 life."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c003","name":"Island","layout":"normal","type_line":"Basic Land — Island","oracle_text":""}"#,
    ];
    let pack = CardPack::from_json_lines(&rows.join("\n")).expect("two cards");
    let card = |name: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_name(name).expect("card"),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card("Lone Reveal", P1, ZoneKind::Battlefield)];
    for player in [P1, P2] {
        cards.extend((0..4).map(|_| card("Island", player, ZoneKind::Library)));
    }
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut game = MagicEngine::new_puzzle(MatchId(*b"content-parts-04"), [7; 32], pack, &setup)
        .expect("puzzle");
    let mut driver = Driver::new();
    for _ in 0..64 {
        let (player, command) = match game.active_flow().priority {
            PriorityState::Window { holder, .. } => (holder, MagicCommand::PassPriority),
            PriorityState::Unavailable => {
                let active = game.active_player().expect("active player");
                let command = MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: game.next_player(active),
                    bands: Vec::new(),
                };
                (active, command)
            }
            PriorityState::TriggerPlacement { .. } => panic!("no trigger waits"),
        };
        let outcome = driver.submit(&mut game, player, command, String::new());
        if !matches!(outcome, MagicOutcome::Committed(_)) {
            assert_eq!(game.active_player(), Some(P1));
            return;
        }
        driver.next_command += 1;
    }
    panic!("no draw of the first player asks to reveal");
}

/// A player may name any card, also one that no deck of the match holds (CR
/// 201.4), and the answer is the same as with the whole pack. A refused name
/// reads the same whether or not the match holds the card, so the refusal
/// tells nothing about the decks.
#[test]
fn a_match_pack_admits_the_card_names_of_the_release() {
    let [mage, plains, island] = ["Meddling Mage", "Plains", "Island"].map(named);
    let cards = BTreeSet::from([mage, plains, island]);
    let card = |definition, zone| PuzzleCard {
        definition,
        owner: P1,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            card(mage, ZoneKind::Hand),
            card(plains, ZoneKind::Battlefield),
            card(island, ZoneKind::Battlefield),
        ],
    };
    let asking = |pack: CardPack| {
        let mut game =
            MagicEngine::new_puzzle(MatchId(*b"content-parts-05"), [7; 32], pack, &setup)
                .expect("puzzle");
        let mut driver = Driver::new();
        let mut send = |game: &mut MagicEngine, player, command| {
            let outcome = driver.submit(game, player, command, String::new());
            if matches!(outcome, MagicOutcome::Committed(_)) {
                driver.next_command += 1;
            }
            outcome
        };
        for land in [plains, island] {
            let source = game
                .objects_in(game.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|&object| game.card_definition(object) == Some(land))
                .expect("land");
            let activation = ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            };
            let command = MagicCommand::ActivateManaAbility { activation };
            send(&mut game, P1, command);
        }
        let object = object_in(&game, Some(P1), ZoneKind::Hand, oracle(mage));
        let mut outcome = send(&mut game, P1, MagicCommand::CastSpell { object });
        while let MagicOutcome::SuspendedPayment(pending) = &outcome {
            let step = floating_step(&game, pending).expect("floating mana pays");
            let player = pending.player;
            outcome = send(&mut game, player, step);
        }
        send(&mut game, P1, MagicCommand::PassPriority);
        let outcome = send(&mut game, P2, MagicCommand::PassPriority);
        assert!(
            matches!(outcome, MagicOutcome::SuspendedValueChoice(_)),
            "{outcome:?}"
        );
        (game, driver)
    };
    let name = |card: &str| {
        release()
            .pack
            .catalog
            .registries
            .card_names
            .id_for(card)
            .unwrap_or_else(|| panic!("released name {card}"))
    };
    let answer = |game: &mut MagicEngine, driver: &mut Driver, card: &str| {
        let pending = game.pending_value_decision().expect("name choice");
        let mut meta = driver.meta(game, pending.player);
        meta.command_id = game.pending_command_id().expect("pending command");
        // A name chosen as a permanent enters lists no candidate.
        assert!(pending.candidates.is_empty());
        let command = MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: DecisionValue::CardName(name(card)),
        };
        game.submit(meta, command)
    };
    let views = |game: &MagicEngine| [P1, P2].map(|player| presented(game, player));

    let (mut whole, mut whole_driver) = asking(super::test_support::supported_playtest_pack());
    let (mut parts, mut parts_driver) = asking(match_pack(&cards));
    assert_eq!(views(&whole), views(&parts));
    // A land of the match, a land outside it and the name of a token only.
    let refused = answer(&mut parts, &mut parts_driver, "Island");
    assert!(!matches!(refused, MagicOutcome::Committed(_)));
    for card in ["Island", "Wasteland", "Treasure"] {
        assert_eq!(answer(&mut whole, &mut whole_driver, card), refused);
        assert_eq!(answer(&mut parts, &mut parts_driver, card), refused);
        assert_eq!(views(&whole), views(&parts), "views after {card}");
    }
    assert!(matches!(
        answer(&mut whole, &mut whole_driver, ABSENT_NAME),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        answer(&mut parts, &mut parts_driver, ABSENT_NAME),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(views(&whole), views(&parts));
    let restored = MagicEngine::from_serialization_record(
        parts.card_pack().clone(),
        parts.serialization_record(),
    )
    .expect("restore with the match pack");
    assert_eq!(restored.state(), parts.state());
}
