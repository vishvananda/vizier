use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic::state::{ObjectRole, PhaseKind, StepKind, ZoneKind};
use vizier_magic::{
    CardPack, CommandOrigin, ExecutionMode, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicOutcome, ManaAbilityActivation, ManaPaymentChoice, Target,
};

use crate::scenario::{Action, Scenario, land};

pub type Command = (MagicCommandMeta, MagicCommand);
pub struct Transcript {
    pub initial: MagicEngine,
    pub commands: Vec<Command>,
    pub final_engine: MagicEngine,
}

pub fn prepare(scenario: &Scenario, mode: ExecutionMode) -> Transcript {
    #[cfg(not(feature = "supported-pack"))]
    let path = std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/vertical-slice.vzc"
    ));
    #[cfg(feature = "supported-pack")]
    let path = vizier_content_magic::content_parts::supported_playtest_pack();
    let pack = CardPack::load(&path, None).expect("published comparison pack");
    let decks = [0, 1].map(|p| {
        (
            PlayerId(p as u32 + 1),
            scenario
                .deck(p)
                .iter()
                .rev()
                .map(|name| pack.id_for_name(name).unwrap())
                .collect(),
        )
    });
    let mut engine =
        MagicEngine::new_with_opening_hands(MatchId(*b"engine-compare-1"), [1; 32], pack, decks, 7)
            .unwrap();
    engine.set_execution_mode(mode);
    engine.set_work_budget(4096).unwrap();
    let initial = engine.clone();
    let mut driver = Driver {
        engine,
        commands: Vec::new(),
        next_id: 1,
        mode,
    };
    for action in &scenario.actions {
        driver.action(*action);
    }
    assert!(
        driver.engine.project(PlayerId(1)).terminal.is_some(),
        "game must finish"
    );
    assert_eq!(
        driver.engine.project(PlayerId(1)).terminal.unwrap().winners,
        [PlayerId(1)]
    );
    let lives: Vec<_> = driver
        .engine
        .state()
        .root_instance()
        .players
        .values()
        .map(|p| p.life.get())
        .collect();
    assert_eq!(lives, scenario.expected_life);
    Transcript {
        initial,
        commands: driver.commands,
        final_engine: driver.engine,
    }
}

struct Driver {
    engine: MagicEngine,
    commands: Vec<Command>,
    next_id: u64,
    mode: ExecutionMode,
}

impl Driver {
    fn submit(&mut self, player: u32, command: MagicCommand) -> MagicOutcome {
        let meta = MagicCommandMeta {
            match_id: self.engine.match_id(),
            command_id: ClientCommandId(self.next_id),
            actor: ActorId(u64::from(player)),
            player: PlayerId(player),
            base_revision: self.engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        self.next_id += 1;
        self.submit_meta(meta, command)
    }

    fn submit_meta(&mut self, meta: MagicCommandMeta, command: MagicCommand) -> MagicOutcome {
        self.commands.push((meta, command.clone()));
        let result = self.engine.submit(meta, command);
        assert!(
            !matches!(
                result,
                MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_)
            ),
            "{result:?}: {:?}",
            self.commands.last()
        );
        if self.mode == ExecutionMode::Search {
            self.engine.experimental_trim_search_history();
        } else if let Some(batch) = self.engine.batches().last() {
            // Preparation is untimed: verify every live incremental root
            // against a fresh encoding before using the transcript for timing.
            assert_eq!(batch.state_hash, self.engine.state().canonical_hash());
        }
        result
    }

    fn idle(&mut self) {
        let view = self.engine.project(PlayerId(1));
        if let Some(player) = view.priority.holder {
            self.submit(player.0, MagicCommand::PassPriority);
        } else {
            let active = view.turn.active_player.unwrap().0;
            match view.turn.step {
                Some(StepKind::DeclareAttackers) => {
                    self.submit(active, attack_command(active, vec![]));
                }
                Some(StepKind::DeclareBlockers) => {
                    self.submit(3 - active, MagicCommand::DeclareBlockers { blocks: vec![] });
                }
                step => panic!("no ordinary decision at {step:?}"),
            }
        }
    }

    fn until(&mut self, mut done: impl FnMut(&MagicEngine) -> bool) {
        for _ in 0..1000 {
            if done(&self.engine) {
                return;
            }
            self.idle();
        }
        panic!("script did not reach its next boundary");
    }

    fn object(&self, player: u32, zone: ZoneKind, name: &str, untapped: bool) -> ObjectId {
        let def = self.engine.card_pack().id_for_name(name).unwrap();
        let location = self
            .engine
            .state()
            .active_flow_context()
            .unwrap()
            .location(
                zone,
                (zone != ZoneKind::Battlefield).then_some(PlayerId(player)),
            )
            .unwrap();
        self.engine
            .state()
            .objects()
            .iter()
            .find_map(|(id, o)| {
                let same = o.location == location
                    && o.representation
                        .card_like()
                        .and_then(|c| c.card_definition())
                        == Some(def);
                let allowed = match &o.role {
                    ObjectRole::Permanent(p) => {
                        p.base_controller == PlayerId(player) && (!untapped || !p.tapped)
                    }
                    _ => true,
                };
                (same && allowed).then_some(id)
            })
            .unwrap_or_else(|| panic!("missing {name} for P{player} in {zone:?}"))
    }

    fn tap(&mut self, player: u32) {
        let source = self.object(player, ZoneKind::Battlefield, land(player), true);
        self.submit(
            player,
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

    fn cast(&mut self, player: u32, name: &str, target: Option<Target>) {
        let object = self.object(player, ZoneKind::Hand, name, false);
        let mut outcome = self.submit(player, MagicCommand::CastSpell { object });
        let meta = self.commands.last().unwrap().0;
        if let Some(target) = target {
            let MagicOutcome::Suspended(decision) = outcome else {
                panic!("target: {outcome:?}")
            };
            outcome = self.submit_meta(meta, decision.choose_single(target).unwrap());
        }
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            outcome = self.submit_meta(
                meta,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            );
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        self.until(|engine| {
            engine.project(PlayerId(1)).terminal.is_some()
                || engine.project(PlayerId(1)).priority.stack_size == 0
        });
    }

    fn action(&mut self, action: Action) {
        match action {
            Action::Main { turn, player } => self.until(|engine| {
                let view = engine.project(PlayerId(1));
                view.turn.ordinal == turn
                    && view.turn.active_player == Some(PlayerId(player))
                    && view.turn.phase == PhaseKind::PrecombatMain
                    && view.turn.step.is_none()
            }),
            Action::Land { player } => {
                let object = self.object(player, ZoneKind::Hand, land(player), false);
                self.submit(player, MagicCommand::PlayLand { object });
            }
            Action::Bear { player } => {
                self.tap(player);
                self.tap(player);
                self.cast(player, "Grizzly Bears", None);
            }
            Action::BoltPlayer { player } => {
                self.tap(player);
                self.cast(
                    player,
                    "Lightning Bolt",
                    Some(Target::Player(PlayerId(3 - player))),
                );
            }
            Action::BoltBear { player } => {
                let bear = self.object(3 - player, ZoneKind::Battlefield, "Grizzly Bears", false);
                self.tap(player);
                self.cast(player, "Lightning Bolt", Some(Target::Object(bear)));
            }
            Action::Attack { player } => {
                self.until(|engine| {
                    let view = engine.project(PlayerId(1));
                    view.turn.step == Some(StepKind::DeclareAttackers)
                        && view.priority.holder.is_none()
                });
                let bear = self.object(player, ZoneKind::Battlefield, "Grizzly Bears", true);
                self.submit(player, attack_command(player, vec![bear]));
            }
            Action::Check { life, battlefield } => {
                let view = self.engine.project(PlayerId(1));
                let lives: Vec<_> = self
                    .engine
                    .state()
                    .root_instance()
                    .players
                    .values()
                    .map(|p| p.life.get())
                    .collect();
                assert_eq!(lives, life);
                for (p, count) in battlefield.into_iter().enumerate() {
                    assert_eq!(
                        view.battlefield
                            .iter()
                            .filter(|o| o.controller == PlayerId(p as u32 + 1))
                            .count(),
                        count
                    );
                }
            }
        }
    }
}

fn attack_command(player: u32, attackers: Vec<ObjectId>) -> MagicCommand {
    MagicCommand::DeclareAttackers {
        attacker_defenders: vec![],
        attackers,
        defender: PlayerId(3 - player),
        bands: vec![],
    }
}
