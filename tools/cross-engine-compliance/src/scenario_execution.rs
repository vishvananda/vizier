//! Drive the structured Cantrip steps through Vizier and its recipient boundary.

use super::*;

impl Scenario {
    pub(super) fn new(
        script: &GameScript,
        catalog: &ScenarioCatalog,
        seed: [u8; 32],
        starting_player: PlayerId,
        starting_chooser: Option<PlayerId>,
    ) -> Result<Self> {
        let ScenarioCatalog {
            pack,
            names: deck_names,
        } = catalog;
        let seats = &SEATS[..script.decks.len()];
        let mut decks = seats
            .iter()
            .map(|&player| (player, Vec::new()))
            .collect::<Vec<_>>();
        for ((_, names), deck) in decks.iter_mut().zip(&script.decks) {
            for entry in deck.iter().rev() {
                let id = deck_names.definition(pack, &entry.card).ok_or_else(|| {
                    ComplianceError::unsupported(format!(
                        "Vizier has no admitted card {:?}",
                        entry.card
                    ))
                })?;
                names.extend(std::iter::repeat_n(id, entry.copies));
            }
        }
        let life = if script.commander { 40 } else { 20 };
        let mut topology =
            TopologyDescriptor::standard_two_player([SEATS[0], SEATS[1]], life.into());
        topology.active_player = starting_player;
        topology.players = seats
            .iter()
            .copied()
            .enumerate()
            .map(|(seat, player)| PlayerTopology {
                seat: SeatId(seat as u32),
                player,
                starting_life: life.into(),
            })
            .collect();
        let mut hand_sizes = Vec::new();
        let mut emblems = Vec::new();
        for (player, variant) in topology.players.iter_mut().zip(&script.variant) {
            for name in &variant.emblems {
                use vizier_magic::state::emblem::FixtureEmblem;
                let emblem = match name.as_str() {
                    "Chandra, Awakened Inferno emblem" => FixtureEmblem::ChandraAwakenedInferno,
                    _ => {
                        return Err(ComplianceError::unsupported(format!(
                            "unknown fixture emblem {name:?}"
                        )));
                    }
                };
                emblems.push((player.player, emblem));
            }
            if let Some(life) = variant.starting_life {
                player.starting_life = i64::from(life).into();
            }
            hand_sizes.push(HandSizeSetup {
                player: player.player,
                starting: variant.starting_hand_size,
                maximum: variant
                    .maximum_hand_size
                    .map(|size| u16::try_from(size).expect("validated maximum")),
            });
        }
        for &(seat, life) in &script.life {
            topology.players[seat].starting_life = i64::from(life).into();
        }
        let with_emblems = (!emblems.is_empty())
            .then(|| vizier_compliance::with_variant_emblem_templates(pack, &emblems))
            .transpose()?;
        let pack = with_emblems.as_ref().unwrap_or(pack);
        let outside_game = seats
            .iter()
            .copied()
            .zip(&script.sideboards)
            .filter(|(_, sideboard)| !sideboard.is_empty())
            .map(|(player, sideboard)| {
                let mut cards = Vec::new();
                for entry in sideboard {
                    if entry.copies > 1000 || cards.len() + entry.copies > 1000 {
                        return Err(ComplianceError::unsupported("sideboard exceeds 1000 cards"));
                    }
                    let definition = deck_names.definition(pack, &entry.card).ok_or_else(|| {
                        ComplianceError::unsupported(format!(
                            "Vizier has no admitted sideboard card {:?}",
                            entry.card
                        ))
                    })?;
                    cards.extend(std::iter::repeat_n(definition, entry.copies));
                }
                Ok((player, cards))
            })
            .collect::<Result<Vec<_>>>()?;
        let engine = if script.commander {
            let mut commanders = Vec::new();
            for (seat, cards) in script.commanders.iter().enumerate() {
                for entry in cards {
                    let definition = deck_names.definition(pack, &entry.card).ok_or_else(|| {
                        ComplianceError::unsupported(format!(
                            "Vizier has no admitted commander {:?}",
                            entry.card
                        ))
                    })?;
                    commanders.push((seats[seat], definition));
                }
            }
            MagicEngine::new_with_fixture_commanders(
                SCENARIO_MATCH,
                seed,
                pack.clone(),
                &topology,
                decks,
                &hand_sizes,
                &commanders,
            )
        } else if let Some(chooser) = starting_chooser {
            MagicEngine::new_with_starting_player_choice(
                SCENARIO_MATCH,
                seed,
                pack.clone(),
                &topology,
                decks,
                &hand_sizes,
                chooser,
            )
        } else if outside_game.is_empty() {
            MagicEngine::new_with_hand_sizes(
                SCENARIO_MATCH,
                seed,
                pack.clone(),
                &topology,
                decks,
                &hand_sizes,
            )
        } else {
            // The explicit-opening form is handled only through the full
            // opening procedure. Regular scenarios already keep both hands.
            MagicEngine::new_with_topology_and_outside_game(
                SCENARIO_MATCH,
                seed,
                pack.clone(),
                &topology,
                decks,
                outside_game,
                7,
            )
        }
        .map_err(|error| ComplianceError::invalid(format!("Vizier game setup: {error:?}")))?;
        let engine = if emblems.is_empty() {
            engine
        } else {
            engine.with_fixture_emblems(&emblems).map_err(|error| {
                ComplianceError::invalid(format!("Vizier emblem setup: {error:?}"))
            })?
        };
        let clients = PlayerViewSession::new(&engine)?;
        let mana_undo = script
            .steps
            .iter()
            .any(|step| {
                matches!(
                    step,
                    ScriptStep::Action(action) | ScriptStep::Refused { action, .. }
                        if action.verb == ScriptVerb::Undo
                )
            })
            .then(mana_undo::Journal::default);
        let mut scenario = Self {
            engine,
            clients,
            seats,
            payment_draft: None,
            mana_assignment_menu: None,
            failed_controlled_payment: None,
            block_takeback: None,
            life_election: None,
            ordered_payment: None,
            mana_undo,
        };
        if script.opening {
            return Ok(scenario);
        }
        // Scenarios without explicit opening steps keep the given first seven.
        for _ in seats {
            let mut ready = None;
            for &player in seats {
                if scenario.read(player, |view| {
                    offered(view, VisibleActionKind::KeepOpeningHand, None)
                })? {
                    ready = Some(player);
                    break;
                }
            }
            let Some(player) = ready else { break };
            scenario.commit(player, MagicCommand::KeepOpeningHand)?;
        }
        Ok(scenario)
    }

    pub(super) fn read<T>(
        &mut self,
        actor: PlayerId,
        inspect: impl FnOnce(&MagicView) -> T,
    ) -> Result<T> {
        self.read_recipient(actor, |view| inspect(view.view()))
    }

    pub(super) fn read_recipient<T>(
        &mut self,
        actor: PlayerId,
        inspect: impl FnOnce(&vizier_magic::PlayerView) -> T,
    ) -> Result<T> {
        self.clients.read(&self.engine, actor, inspect)
    }

    pub(super) fn commit(&mut self, actor: PlayerId, command: MagicCommand) -> Result<()> {
        let outcome = self.clients.submit(&mut self.engine, actor, command)?;
        choices::post_action(outcome)
    }

    pub(super) fn until(&mut self, is_ready: impl Fn(&MagicView) -> bool) -> Result<()> {
        for _ in 0..MAX_ADVANCE {
            if self.read(FIRST, &is_ready)? {
                return Ok(());
            }
            self.idle()?;
        }
        Err(ComplianceError::invalid(
            "scenario did not reach the next instruction",
        ))
    }

    pub(super) fn wait(&mut self, wait: &WaitStep, next: &[ScriptStep]) -> Result<()> {
        let actor = PlayerId(wait.bot as u32);
        let matches_turn = |view: &MagicView| {
            view.turn.active_player == Some(actor)
                && wait
                    .turn
                    .is_none_or(|turn| u64::from(turn) == view.turn.ordinal)
        };
        if wait.step == TurnStep::Untap {
            for _ in 0..MAX_ADVANCE {
                let (ordinal, active, step) = self.read(actor, |view| {
                    (view.turn.ordinal, view.turn.active_player, view.turn.step)
                })?;
                if active == Some(actor) && wait.turn.is_none_or(|turn| ordinal == u64::from(turn))
                {
                    if step == Some(StepKind::Untap) {
                        return Ok(());
                    }
                    if wait.turn.is_some() || step == Some(StepKind::Upkeep) {
                        break;
                    }
                }
                if wait.turn.is_some_and(|turn| ordinal > u64::from(turn)) {
                    break;
                }
                // Optional untaps suspend the command that advances the turn.
                // At the prompt the previous turn is still the committed one.
                if wait
                    .turn
                    .is_none_or(|turn| ordinal.checked_add(1) == Some(u64::from(turn)))
                {
                    for &viewer in self.seats {
                        let upcoming_untap =
                            self.clients.read(&self.engine, viewer, |recipient| {
                                let graph = recipient.recipient().graph();
                                graph
                                    .pending_optional_untap
                                    .as_ref()
                                    .is_some_and(|untap| untap.decision_player == actor)
                                    || graph
                                        .pending_constrained_untap
                                        .as_ref()
                                        .is_some_and(|untap| untap.decision_player == actor)
                            })?;
                        if upcoming_untap {
                            return Ok(());
                        }
                    }
                }
                self.idle()?;
            }
            return Err(ComplianceError::unsupported(
                "PlayerView has no checkpoint at the requested untap step",
            ));
        }
        if wait.step == TurnStep::Draw {
            return self.wait_for_draw(actor, wait, matches_turn);
        }
        if wait.step != TurnStep::Cleanup {
            self.until(|view| matches_turn(view) && step_name(&view.turn) == wait.step.short())?;
            if wait.step.short() == "Blockers"
                && next
                    .iter()
                    .take_while(|step| matches!(step, ScriptStep::Check { .. }))
                    .any(|step| {
                        matches!(step, ScriptStep::Check { expectation, .. }
                    if client::observes_blocker_priority(expectation, actor))
                    })
            {
                // An observation at priority implies that the script's default
                // empty declaration has already been made.
                for &chooser in self.seats {
                    if self.read(chooser, |view| {
                        offered(view, VisibleActionKind::DeclareBlockers, None)
                    })? {
                        self.commit(
                            chooser,
                            MagicCommand::DeclareBlockers { blocks: Vec::new() },
                        )?;
                        break;
                    }
                }
            }
            return Ok(());
        }

        let mut end_step = None;
        for _ in 0..MAX_ADVANCE {
            let (ordinal, matches_turn, step, discard, terminal) =
                self.clients.read(&self.engine, actor, |recipient| {
                    let view = recipient.view();
                    (
                        view.turn.ordinal,
                        matches_turn(view),
                        view.turn.step,
                        recipient
                            .recipient()
                            .graph()
                            .pending_cleanup_discard
                            .is_some(),
                        view.terminal.is_some(),
                    )
                })?;
            // The discard suspends the advance from the end step into the next turn.
            if matches_turn && (discard || step == Some(StepKind::Cleanup)) {
                return Ok(());
            }
            if terminal
                || wait
                    .turn
                    .map(u64::from)
                    .or(end_step)
                    .is_some_and(|turn| ordinal > turn)
            {
                break;
            }
            if matches_turn && step == Some(StepKind::End) {
                end_step = Some(ordinal);
            }
            self.idle()?;
        }
        Err(ComplianceError::unsupported(
            "PlayerView has no observable cleanup boundary for this wait",
        ))
    }

    pub(super) fn wait_for_draw(
        &mut self,
        actor: PlayerId,
        wait: &WaitStep,
        matches_turn: impl Fn(&MagicView) -> bool,
    ) -> Result<()> {
        for _ in 0..MAX_ADVANCE {
            let (ordinal, requested_turn, is_draw) = self.read(actor, |view| {
                (
                    view.turn.ordinal,
                    matches_turn(view),
                    view.turn.step == Some(StepKind::Draw),
                )
            })?;
            if requested_turn {
                if is_draw {
                    return Ok(());
                }
                for &viewer in self.seats {
                    let replacement_before_draw =
                        self.clients.read(&self.engine, viewer, |recipient| {
                            recipient
                                .recipient()
                                .graph()
                                .pending_draw_replacement
                                .as_ref()
                                .is_some_and(|draw| {
                                    draw.stack_object.is_none() && draw.draw_player == actor
                                })
                        })?;
                    if replacement_before_draw {
                        return Ok(());
                    }
                }
            }
            if wait.turn.is_some_and(|turn| ordinal > u64::from(turn)) {
                break;
            }
            self.idle()?;
        }
        Err(ComplianceError::invalid(
            "scenario did not reach the requested draw step",
        ))
    }

    pub(super) fn handover(&mut self, handover: &HandoverStep) -> Result<()> {
        let verb = handover.verb.expect("validated handover kind");
        for _ in 0..MAX_ADVANCE {
            for &actor in self.seats {
                if handover.bot != 0 && actor.0 != handover.bot as u32 {
                    continue;
                }
                if self
                    .clients
                    .read(&self.engine, actor, |view| choices::prompt(view, verb))?
                {
                    return Ok(());
                }
            }
            self.idle()?;
        }
        Err(ComplianceError::unsupported(
            "handover did not reach its matching PlayerView prompt",
        ))
    }

    pub(super) fn idle(&mut self) -> Result<()> {
        transcript::record(self, "idle");
        for &player in self.seats {
            let final_bottom = self.read(player, |view| {
                view.object_group
                    .as_ref()
                    .filter(|group| {
                        group.kind == vizier_magic::ObjectGroupChoiceKind::OpeningHandBottom
                            && group.mulligan_again_available == Some(false)
                            && group.minimum as usize == group.candidates.len()
                            && group.minimum == group.maximum
                    })
                    .cloned()
            })?;
            if let Some(group) = final_bottom {
                return choices::bottom_equivalent_cards(self, player, &group);
            }
            if payment::finish_for(self, player, &[], &[], None)?.is_some() {
                return Ok(());
            }
            if choices::try_choice(self, player, None)? {
                return Ok(());
            }
            if combat::assign(self, player, None)? {
                return Ok(());
            }
            if let Some((kind, defender)) = self.read(player, |view| {
                [
                    VisibleActionKind::PassPriority,
                    VisibleActionKind::KeepOpeningHand,
                    VisibleActionKind::DeclareAttackers,
                    VisibleActionKind::DeclareBlockers,
                ]
                .into_iter()
                .find_map(|kind| {
                    let offer = view
                        .actions
                        .iter()
                        .find(|offer| offer.kind == kind && offer.source.is_none())?;
                    Some((kind, offer.player_candidates.first().copied()))
                })
            })? {
                let command = match kind {
                    VisibleActionKind::PassPriority => MagicCommand::PassPriority,
                    VisibleActionKind::KeepOpeningHand => MagicCommand::KeepOpeningHand,
                    VisibleActionKind::DeclareAttackers => MagicCommand::DeclareAttackers {
                        attackers: Vec::new(),
                        defender: defender.ok_or_else(|| {
                            ComplianceError::invalid("the attack declaration has no defender")
                        })?,
                        attacker_defenders: Vec::new(),
                        bands: Vec::new(),
                    },
                    VisibleActionKind::DeclareBlockers => {
                        MagicCommand::DeclareBlockers { blocks: Vec::new() }
                    }
                    _ => unreachable!("idle offers"),
                };
                return self.commit(player, command);
            }
        }
        if self.read(FIRST, |view| view.terminal.is_some())? {
            return Err(ComplianceError::invalid(
                "game ended before reaching the next instruction",
            ));
        }
        for &player in self.seats {
            let waiting = self.read(player, |view| {
                let shape = choices::decision_shape(view)?;
                let prompt = view
                    .object_choice
                    .as_ref()
                    .map(|choice| choice.prompt.as_str())
                    .or_else(|| {
                        view.object_group
                            .as_ref()
                            .map(|choice| choice.prompt.as_str())
                    });
                Some(prompt.map_or_else(
                    || format!("game is waiting for {shape} from Bot{}", player.0),
                    |prompt| {
                        format!(
                            "game is waiting for {shape} from Bot{} ({prompt})",
                            player.0
                        )
                    },
                ))
            })?;
            if let Some(waiting) = waiting {
                return Err(ComplianceError::unsupported(waiting));
            }
        }
        Err(ComplianceError::unsupported(
            "game has no supported PlayerView action or visible decision",
        ))
    }

    pub(super) fn opening_choice(
        &mut self,
        step: &ActionStep,
        next: Option<&ScriptStep>,
    ) -> Result<usize> {
        let actor = PlayerId(step.bot as u32);
        let group = self.read(actor, |view| {
            view.object_group
                .as_ref()
                .filter(|group| {
                    group.kind == vizier_magic::ObjectGroupChoiceKind::OpeningHandBottom
                })
                .cloned()
        })?;
        let mut consumed = 0;
        if let Some(group) = group {
            match step.verb {
                ScriptVerb::Keep => {
                    let Some(ScriptStep::Action(next)) = next.filter(|next| {
                        matches!(next, ScriptStep::Action(action)
                            if action.verb == ScriptVerb::Choose && action.bot == step.bot)
                    }) else {
                        return Err(ComplianceError::unsupported(
                            "keeping the mulligan needs its following bottom-card choice",
                        ));
                    };
                    if !choices::try_choice(self, actor, Some(next))? {
                        return Err(ComplianceError::fault(
                            "missing visible mulligan bottom choice",
                        ));
                    }
                    consumed = 1;
                }
                ScriptVerb::Mulligan if group.mulligan_again_available == Some(true) => {
                    choices::bottom_equivalent_cards(self, actor, &group)?;
                }
                _ => return Err(ComplianceError::invalid("another mulligan is not offered")),
            }
        }
        self.action(step, next.map_or(&[], std::slice::from_ref))?;
        Ok(consumed)
    }

    pub(super) fn action(&mut self, step: &ActionStep, next: &[ScriptStep]) -> Result<usize> {
        use VisibleActionKind as K;
        let actor = PlayerId(step.bot as u32);
        if step.verb == ScriptVerb::Undo {
            return mana_undo::restore(self, actor).map(|()| 0);
        }
        if step.verb == ScriptVerb::Concede {
            return self.commit(actor, MagicCommand::Concede).map(|()| 0);
        }
        if matches!(
            step.verb,
            ScriptVerb::Discard
                | ScriptVerb::Modes
                | ScriptVerb::Triggers
                | ScriptVerb::Target
                | ScriptVerb::Choose
                | ScriptVerb::Accept
                | ScriptVerb::Decline
                | ScriptVerb::Search
                | ScriptVerb::Arrange
                | ScriptVerb::Divide
                | ScriptVerb::AssignDamage
                | ScriptVerb::Number
                | ScriptVerb::ChoosePlayer
                | ScriptVerb::Replace
                | ScriptVerb::PayCost
                | ScriptVerb::Cancel
                | ScriptVerb::Name
                | ScriptVerb::Colors
        ) {
            return self.choose(actor, step, next);
        }
        let kind = match step.verb {
            ScriptVerb::Attack => K::DeclareAttackers,
            ScriptVerb::Block => K::DeclareBlockers,
            ScriptVerb::Pass => K::PassPriority,
            ScriptVerb::Keep => K::KeepOpeningHand,
            ScriptVerb::Mulligan => K::Mulligan,
            ScriptVerb::Play => K::PlayLand,
            ScriptVerb::Cast => cast_kind(step).expect("validated cast form"),
            ScriptVerb::Activate if step.zone.is_none() => K::TakeSpecialAction,
            ScriptVerb::Activate => K::ActivateManaAbility,
            ScriptVerb::Foretell | ScriptVerb::Suspend => K::ActivateAbility,
            _ => unreachable!("validated scenario action"),
        };
        let target = step.named("Target").or_else(|| step.positional().next());
        let start_turn = self.read(actor, |view| view.turn.ordinal)?;
        for _ in 0..MAX_ADVANCE {
            if self.read(actor, |view| view.turn.ordinal)?
                > start_turn + u64::from(cantrip_script::run::TURNS_TO_WAIT)
            {
                break;
            }
            if step.verb == ScriptVerb::Activate {
                if let Some(consumed) =
                    payment::try_resolution_mana_variant(self, actor, step, next)?
                {
                    return Ok(consumed);
                }
                if payment::try_forced_mana(self, actor, step)?
                    || payment::try_resolution_mana(self, actor, step)?
                {
                    return Ok(0);
                }
            }
            if matches!(kind, K::DeclareAttackers | K::DeclareBlockers) {
                if self.read(actor, |view| offered(view, kind, None))?
                    && let Some(consumed) = combat::try_declare(self, actor, step, kind, next)?
                {
                    return Ok(consumed);
                }
            } else if kind == K::TakeSpecialAction {
                let effect = self.clients.read(&self.engine, actor, |view| {
                    objects::special_offer(
                        view,
                        self.engine.card_pack(),
                        step.card.as_deref().expect("validated effect source"),
                    )
                })??;
                if let Some(effect) = effect {
                    mana_undo::begin(self, actor);
                    let outcome =
                        self.clients
                            .take_special_offer(&mut self.engine, actor, effect)?;
                    return choices::post_action(outcome).map(|()| 0);
                }
            } else {
                let variant = self.clients.read(&self.engine, actor, |view| {
                    payment::choose_priority_mana_variant(
                        view,
                        self.engine.card_pack(),
                        actor,
                        step,
                        next.first(),
                    )
                })??;
                let (selected, variant_steps) = match variant {
                    Some(payment::PriorityManaChoice::Select(offer)) => (Some(*offer), 1),
                    Some(payment::PriorityManaChoice::Cancel) => return Ok(1),
                    None => (
                        self.clients.read(&self.engine, actor, |view| {
                            select_action(view, self.engine.card_pack(), actor, step, kind)
                        })??,
                        0,
                    ),
                };
                if let Some(offer) = selected {
                    let no_source = match kind {
                        K::PassPriority => Some(MagicCommand::PassPriority),
                        K::KeepOpeningHand => Some(MagicCommand::KeepOpeningHand),
                        K::Mulligan => Some(MagicCommand::Mulligan),
                        _ => None,
                    };
                    if let Some(command) = no_source {
                        return self.commit(actor, command).map(|()| 0);
                    }
                    let source = self.bind(
                        actor,
                        offer
                            .source
                            .ok_or_else(|| ComplianceError::fault("action has no source"))?,
                    )?;
                    let ordinal = || {
                        offer
                            .ability_ordinal
                            .ok_or_else(|| ComplianceError::fault("ability offer lacks ordinal"))
                    };
                    let command = match offer.kind {
                        K::PlayLand => MagicCommand::PlayLand { object: source },
                        K::CastSpell => MagicCommand::CastSpell { object: source },
                        K::PlayBackFace => MagicCommand::PlayBackFace { object: source },
                        K::ActivateManaAbility => MagicCommand::ActivateManaAbility {
                            activation: ManaAbilityActivation {
                                source,
                                ability_ordinal: ordinal()?,
                                mana_kind: offer.mana_kind,
                                sacrifice: None,
                                counters_removed: None,
                            },
                        },
                        K::ActivateAbility => MagicCommand::ActivateAbility {
                            activation: AbilityActivation {
                                source,
                                ability_ordinal: ordinal()?,
                            },
                        },
                        _ => unreachable!("validated action offer"),
                    };
                    let sacrifice_count = if let Some(value) = step.named("X")
                        && offer.kind == K::ActivateAbility
                        && self.clients.read(&self.engine, actor, |recipient| {
                            payment::has_sacrifice_count(recipient, self.engine.card_pack(), &offer)
                        })? {
                        Some(value.parse::<usize>().expect("validated sacrifice count"))
                    } else {
                        None
                    };
                    if offer.kind == K::ActivateManaAbility {
                        mana_undo::begin(self, actor);
                    }
                    let mut extra = variant_steps;
                    if step.verb == ScriptVerb::Cast
                        && offer.kind == K::PlayBackFace
                        && let Some(ScriptStep::Check { expectation, .. }) = next.get(extra)
                        && client::check_prototype_menu(
                            self,
                            expectation,
                            actor,
                            offer.source.expect("cast source"),
                        )?
                    {
                        // Cantrip shows both forms before applying the script's
                        // named election. Vizier uses distinct cast commands.
                        extra += 1;
                    }
                    let fixed =
                        choices::prepare_fixed_activation(self, actor, &offer, &next[extra..])?;
                    let adventure_menu = step.verb == ScriptVerb::Cast
                        && step.zone == Some(ZoneKind::Hand)
                        && offer.kind == K::CastSpell
                        && self.clients.read(&self.engine, actor, |recipient| {
                            recipient
                                .view()
                                .players
                                .iter()
                                .find(|player| player.id == actor)
                                .and_then(|player| {
                                    player
                                        .hand
                                        .iter()
                                        .find(|card| Some(card.handle) == offer.source)
                                })
                                .and_then(|card| {
                                    self.engine.card_pack().catalog().card(card.definition)
                                })
                                .is_some_and(|card| {
                                    card.layout == vizier_content_magic::Layout::Adventure
                                })
                        })?;
                    let adventure = step
                        .named("Ability")
                        .is_some_and(|name| name.eq_ignore_ascii_case("Adventure"));
                    if adventure_menu {
                        let mut fork = choices::probe_fork(self)?;
                        let proposed =
                            fork.clients
                                .submit(&mut fork.engine, actor, command.clone())?;
                        if matches!(
                            choices::adventure_form(&mut fork, proposed, adventure)?,
                            MagicOutcome::Rejected(
                                vizier_magic::CommandRejection::SorceryTiming
                                    | vizier_magic::CommandRejection::CannotPay
                            )
                        ) {
                            self.idle()?;
                            continue;
                        }
                    }
                    transcript::record(self, "offer");
                    let outcome = self.clients.submit(&mut self.engine, actor, command)?;
                    transcript::record(self, "submitted");
                    let outcome = if step.verb == ScriptVerb::Cast && offer.kind == K::CastSpell {
                        choices::cast_cost(
                            self,
                            actor,
                            outcome,
                            step.named("Ability")
                                .and_then(choices::alternative_cost_label),
                        )?
                    } else {
                        outcome
                    };
                    let outcome = if adventure_menu {
                        choices::adventure_form(self, outcome, adventure)?
                    } else {
                        outcome
                    };
                    let outcome = if step.verb == ScriptVerb::Cast
                        && let Some(face) = named_split_face(step)
                    {
                        choices::cast_split_face(self, actor, outcome, face)?
                    } else {
                        outcome
                    };
                    let outcome = if let Some(colors) = step.named("Colors") {
                        choices::choose_mana_bundle(self, actor, outcome, colors)?
                    } else {
                        outcome
                    };
                    if matches!(outcome, MagicOutcome::SuspendedModes(_)) {
                        while let Some(ScriptStep::Check { expectation, .. }) = next.get(extra)
                            && client::observes_modes(expectation, actor)
                        {
                            self.check(expectation)
                                .map_err(|error| line_error(expectation.line, error))?;
                            extra += 1;
                        }
                    }
                    let (mut outcome, casualty_steps) =
                        choices::cast_casualty(self, actor, outcome, &next[extra..])?;
                    extra += casualty_steps;
                    if let Some(count) = sacrifice_count {
                        let names = if count == 0 {
                            Vec::new()
                        } else {
                            let Some(ScriptStep::Action(choice)) =
                                next.get(extra).filter(|choice| {
                                    matches!(choice, ScriptStep::Action(choice)
                                    if choice.bot == step.bot && choice.verb == ScriptVerb::Choose)
                                })
                            else {
                                return Err(ComplianceError::unsupported(
                                    "sacrifice count needs an explicit choice of that many permanents",
                                ));
                            };
                            let names = choice.positional().collect::<Vec<_>>();
                            if names.len() != count || names.len() != choice.arguments.len() {
                                return Err(ComplianceError::invalid("wrong number of sacrifices"));
                            }
                            names
                        };
                        choices::complete_announcement(self, outcome, target, None)?;
                        let selected = payment::try_sacrifice_names(self, actor, &names)?;
                        if count > 0 {
                            if !selected {
                                return Err(ComplianceError::unsupported(
                                    "named sacrifices did not reach a payment choice",
                                ));
                            }
                            extra += 1;
                        }
                        return Ok(extra);
                    }
                    if step.named("X").is_some()
                        && let MagicOutcome::SuspendedModes(mode) = &outcome
                        && let Some(ScriptStep::Action(decision)) = next.get(extra)
                        && decision.bot == step.bot
                        && decision.verb == ScriptVerb::Modes
                    {
                        // A native modal announcement may choose its mode before X.
                        outcome =
                            choices::answer_announcement_mode(self, mode.authority, decision)?;
                        extra += 1;
                    }
                    if matches!(outcome, MagicOutcome::SuspendedVariables(_)) {
                        while let Some(followup) = next.get(extra) {
                            match followup {
                                ScriptStep::Check { expectation, .. }
                                    if client::observes_variable(expectation, actor) =>
                                {
                                    self.check(expectation)
                                        .map_err(|error| line_error(expectation.line, error))?;
                                }
                                ScriptStep::Refused { action, .. }
                                    if step.named("X").is_some()
                                        && variable_continuation(step, Some(followup)) =>
                                {
                                    refusals::check(self, action, next.get(extra + 1))
                                        .map_err(|error| line_error(action.line, error))?;
                                }
                                _ => break,
                            }
                            extra += 1;
                        }
                    }
                    if step.named("X").is_none()
                        && target.is_none()
                        && matches!(&outcome, MagicOutcome::SuspendedVariables(_))
                        && variable_continuation(step, next.get(extra))
                    {
                        return choices::post_action(outcome).map(|()| extra);
                    }
                    choices::complete_announcement(self, outcome, target, step.named("X"))?;
                    if let Some(fixed) = fixed {
                        payment::finish(self, &[], Some(step))?;
                        if let Some(selections) = fixed.confirm(self)? {
                            extra += selections;
                        }
                    }
                    return Ok(extra);
                }
            }
            if let Some(consumed) = self.fund_face_down_action(actor, step, next)? {
                return Ok(consumed);
            }
            self.idle()?;
        }
        Err(ComplianceError::invalid(format!(
            "action never offered: {}",
            step.text
        )))
    }

    pub(super) fn fund_face_down_action(
        &mut self,
        actor: PlayerId,
        step: &ActionStep,
        upcoming: &[ScriptStep],
    ) -> Result<Option<usize>> {
        use VisibleActionKind as K;
        let (kind, label) = match step.verb {
            ScriptVerb::Cast if cast_kind(step) == Some(K::ActivateAbility) => {
                (K::ActivateAbility, "Cast face down")
            }
            ScriptVerb::Activate
                if step.zone == Some(ZoneKind::Battlefield)
                    && step.card.as_deref() == Some("")
                    && step.arguments.is_empty() =>
            {
                (K::ActivateManaAbility, "Turn face up")
            }
            _ => return Ok(None),
        };
        if !matches!(upcoming.first(), Some(ScriptStep::Action(source))
            if source.verb == ScriptVerb::Activate && source.bot == step.bot)
            || !self.read(actor, |view| view.priority.holder == Some(actor))?
        {
            return Ok(None);
        }
        // These native actions pay directly from the pool. Prove the
        // contiguous scripted mana activations fund the offer before applying them.
        let mut fork = choices::probe_fork(self)?;
        for (index, source) in upcoming.iter().enumerate() {
            let ScriptStep::Action(source) = source else {
                break;
            };
            if source.verb != ScriptVerb::Activate
                || source.bot != step.bot
                || source.zone != Some(ZoneKind::Battlefield)
                || !source
                    .arguments
                    .iter()
                    .all(|argument| matches!(argument.key.as_deref(), Some("Color" | "Ability")))
                || !fork.activate_funding_source(actor, source)?
            {
                break;
            }
            let offered = fork.clients.read(&fork.engine, actor, |recipient| {
                select_action(recipient, fork.engine.card_pack(), actor, step, kind)
            })??;
            if offered.is_some_and(|offer| offer.kind == K::ActivateAbility && offer.label == label)
            {
                for source in &upcoming[..=index] {
                    let ScriptStep::Action(source) = source else {
                        unreachable!("validated mana steps")
                    };
                    if !self.activate_funding_source(actor, source)? {
                        return Err(ComplianceError::fault(
                            "funding source changed after verification",
                        ));
                    }
                }
                self.action(step, &[])?;
                return Ok(Some(index + 1));
            }
        }
        Ok(None)
    }

    pub(super) fn activate_funding_source(
        &mut self,
        actor: PlayerId,
        step: &ActionStep,
    ) -> Result<bool> {
        let offer = self.clients.read(&self.engine, actor, |recipient| {
            if recipient.view().priority.holder != Some(actor) {
                return Ok(None);
            }
            select_action(
                recipient,
                self.engine.card_pack(),
                actor,
                step,
                VisibleActionKind::ActivateManaAbility,
            )
        })??;
        let Some(offer) =
            offer.filter(|offer| offer.kind == VisibleActionKind::ActivateManaAbility)
        else {
            return Ok(false);
        };
        let source = self.bind(actor, offer.source.expect("offered mana source"))?;
        let outcome = self.clients.submit(
            &mut self.engine,
            actor,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: offer.ability_ordinal.expect("offered mana ability"),
                    mana_kind: offer.mana_kind,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        )?;
        Ok(matches!(outcome, MagicOutcome::Committed(_)))
    }

    pub(super) fn bind(&self, actor: PlayerId, handle: u64) -> Result<ObjectId> {
        self.clients
            .resolve(actor, handle)
            .ok_or_else(|| ComplianceError::fault("unbound object from PlayerView"))
    }

    pub(super) fn choice_authority(
        &mut self,
        subject: PlayerId,
        verb: ScriptVerb,
    ) -> Result<PlayerId> {
        let owns_prompt = |view: &MagicView| match verb {
            ScriptVerb::Target | ScriptVerb::Divide => view
                .decision
                .as_ref()
                .is_some_and(|choice| choice.subject == subject),
            ScriptVerb::PayCost | ScriptVerb::Number | ScriptVerb::Cancel => {
                view.variable
                    .as_ref()
                    .is_some_and(|choice| choice.subject == subject)
                    || view
                        .payment
                        .as_ref()
                        .is_some_and(|choice| choice.subject == subject)
            }
            ScriptVerb::Modes => view
                .mode
                .as_ref()
                .is_some_and(|choice| choice.subject == subject),
            _ => false,
        };
        if !matches!(
            verb,
            ScriptVerb::Target
                | ScriptVerb::Divide
                | ScriptVerb::PayCost
                | ScriptVerb::Number
                | ScriptVerb::Modes
                | ScriptVerb::Cancel
        ) || self.read(subject, owns_prompt)?
        {
            return Ok(subject);
        }
        for &viewer in self.seats {
            if viewer != subject && self.read(viewer, owns_prompt)? {
                return Ok(viewer);
            }
        }
        Ok(subject)
    }

    pub(super) fn choose(
        &mut self,
        subject: PlayerId,
        step: &ActionStep,
        next: &[ScriptStep],
    ) -> Result<usize> {
        let start = self.read(subject, |view| view.turn.ordinal)?;
        for _ in 0..MAX_ADVANCE {
            if self.read(subject, |view| view.turn.ordinal)?
                > start + u64::from(cantrip_script::run::TURNS_TO_WAIT)
            {
                break;
            }
            let actor = self.choice_authority(subject, step.verb)?;
            transcript::record(self, "choice");
            if choices::try_confirmed_choice(self, actor, step, next.first())? {
                return Ok(1);
            }
            if step.verb == ScriptVerb::Choose
                && let Some(consumed) = choices::try_combat_cost_choice(self, actor, step, next)?
            {
                return Ok(consumed);
            }
            if step.verb == ScriptVerb::Choose
                && let Some(consumed) =
                    choices::try_coordinated_land_choice(self, subject, step, next)?
            {
                return Ok(consumed);
            }
            choices::check_unpaid_upkeep(self, actor, step, next)?;
            if payment::try_assist_contribution(self, actor, step)? {
                return Ok(0);
            }
            if matches!(step.verb, ScriptVerb::Decline | ScriptVerb::PayCost)
                && (payment::try_variable_resolution_cost(self, actor, step)?
                    || payment::try_repeated_destruction_cost(self, actor, step)?)
            {
                return Ok(0);
            }
            if matches!(step.verb, ScriptVerb::Colors | ScriptVerb::Modes)
                && let Some(extra) = choices::try_text_edit(self, actor, step, next)?
            {
                return Ok(extra);
            }
            if step.verb == ScriptVerb::Modes && choices::try_color_set(self, actor, step)? {
                return Ok(0);
            }
            if step.verb == ScriptVerb::Modes
                && let Some(extra) =
                    choices::try_sacrifice_or_damage_mode(self, actor, step, next.first())?
            {
                return Ok(extra);
            }
            if step.verb == ScriptVerb::Modes && payment::try_announced_election(self, actor, step)?
            {
                return Ok(0);
            }
            if step.verb == ScriptVerb::Modes
                && let Some(extra) =
                    payment::try_flash_after_target(self, actor, step, next.first())?
            {
                return Ok(extra);
            }
            if step.verb == ScriptVerb::Modes
                && let Some(extra) =
                    payment::try_teamwork_after_target(self, actor, step, next.first())?
            {
                return Ok(extra);
            }
            if step.verb == ScriptVerb::Modes
                && let Some(extra) = choices::try_modal_blast(self, actor, step, next)?
            {
                return Ok(extra);
            }
            if matches!(step.verb, ScriptVerb::Target | ScriptVerb::Divide)
                && let Some(extra) = choices::try_target_groups(self, actor, step, next)?
            {
                return Ok(extra);
            }
            if step.verb == ScriptVerb::PayCost
                && step.arguments.is_empty()
                && choices::try_resolution_discard_payment(self, actor, step, next.first())?
            {
                return Ok(1);
            }
            if matches!(step.verb, ScriptVerb::Accept | ScriptVerb::PayCost)
                && step.arguments.is_empty()
                && let Some(extra) = choices::try_accept_cost_group(self, actor, next)?
            {
                return Ok(extra);
            }
            if matches!(step.verb, ScriptVerb::Accept | ScriptVerb::Decline) {
                if step.verb == ScriptVerb::Accept
                    && let Some(extra) = payment::try_assist(self, actor, next.first())?
                {
                    return Ok(extra);
                }
                if choices::announce_forced_optional_trigger_target(self, actor)? {
                    continue;
                }
                if choices::try_optional_stored_number(self, actor, step, next)? {
                    return Ok(0);
                }
                if payment::try_alternative_life(self, actor, step, next.first())? {
                    return Ok(1);
                }
                if payment::try_explicit(self, actor, step)? {
                    return Ok(0);
                }
                if let Some(extra) = choices::try_optional(self, actor, step, next.first())? {
                    return Ok(extra);
                }
            }
            if step.verb == ScriptVerb::Choose && payment::decline_unpayable_waterbend(self, actor)?
            {
                continue;
            }
            if step.verb == ScriptVerb::PayCost
                && let Some(consumed) = payment::try_reversed_x_prefix(self, actor, step, next)?
            {
                return Ok(consumed);
            }
            let answered = match step.verb {
                ScriptVerb::Arrange => choices::try_arrange(self, actor, step)?,
                ScriptVerb::AssignDamage => combat::assign(self, actor, Some(step))?,
                ScriptVerb::PayCost => {
                    choices::try_resolution_resource_payment(self, actor, step)?
                        || payment::try_explicit(self, actor, step)?
                }
                ScriptVerb::Cancel => payment::try_explicit(self, actor, step)?,
                ScriptVerb::Choose => {
                    choices::try_empty_reattachment(self, actor, step)?
                        || choices::try_component(self, actor, step)?
                        || payment::try_sacrifice(self, actor, step)?
                        || choices::try_choice(self, actor, Some(step))?
                }
                _ => choices::try_choice(self, actor, Some(step))?,
            };
            if answered {
                return Ok(0);
            }
            let search = (step.verb == ScriptVerb::Search && step.arguments.is_empty())
                .then(|| audit::EmptySearch::before_resolution(&self.engine, subject))
                .flatten();
            self.idle()?;
            if search.is_some_and(|search| search.completed(&self.engine)) {
                return Ok(0);
            }
        }
        if step.named("Times").is_some() {
            return Err(ComplianceError::unsupported(
                "no matching typed resolution payment for Times",
            ));
        }
        Err(ComplianceError::invalid(format!(
            "choice never offered: {}",
            step.text
        )))
    }

    pub(super) fn check(&mut self, expectation: &Expectation) -> Result<()> {
        // An unsupported later assertion must not hide a real earlier replay failure.
        facts::validate(expectation)?;
        facts::check(self, expectation)
    }
}
