//! Local authored starts. Setup uses the normal reducer; play uses normal commands.
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};

use super::{MagicCommandMeta, MagicEngine, MagicOutcome, PLUS_ONE_PLUS_ONE_COUNTER};
use crate::state::{
    DamageState, MagicEventKind, ObjectRole, PermanentState, RegionPlacement, RuleTag, RulesSource,
    Timestamp, ZoneChangeRequest, ZoneKind,
};
use crate::{CardPack, DefinitionId};

/// Rejection from the bounded authored-setup boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PuzzleSetupError {
    Bounds,
    Card,
    Decks,
    Zones,
    Origin,
    Commit,
    Attachment,
}
impl PuzzleSetupError {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Bounds => "puzzle_bounds",
            Self::Card => "puzzle_card",
            Self::Decks => "puzzle_decks",
            Self::Zones => "puzzle_zones",
            Self::Origin => "puzzle_origin",
            Self::Commit => "puzzle_setup_commit",
            Self::Attachment => "puzzle_attachment",
        }
    }
}
impl std::fmt::Display for PuzzleSetupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}
impl std::error::Error for PuzzleSetupError {}

/// A settled card in an authored first-main-phase position.
#[derive(Debug, Clone)]
pub struct PuzzleCard {
    pub definition: DefinitionId,
    pub owner: PlayerId,
    pub zone: ZoneKind,
    pub tapped: bool,
    pub plus_one_counters: u32,
    /// Zero-based index in the same setup, not a runtime object identity.
    pub attached_to: Option<usize>,
}

/// Bounded two-player puzzle setup without opening draws. Entry triggers
/// can start on the stack if their placement needs no player decision.
#[derive(Debug, Clone)]
pub struct PuzzleSetup {
    pub life: [i64; 2],
    pub cards: Vec<PuzzleCard>,
}

impl MagicEngine {
    /// Creates a settled, first-main-phase puzzle. Cards have been controlled
    /// since before this turn; explicit counters are not added a second time.
    ///
    /// # Errors
    /// Rejects unsupported zones, invalid definitions, attachments or quantities.
    /// Returns [`PuzzleSetupError::Commit`] if setup needs a decision before
    /// priority, such as ordering triggers or choosing their targets.
    pub fn new_puzzle(
        match_id: MatchId,
        seed: [u8; 32],
        pack: CardPack,
        setup: &PuzzleSetup,
    ) -> Result<Self, PuzzleSetupError> {
        validate(setup)?;
        let decks = [PlayerId(1), PlayerId(2)].map(|player| {
            (
                player,
                setup
                    .cards
                    .iter()
                    .filter(|card| card.owner == player)
                    .map(|card| card.definition)
                    .collect(),
            )
        });
        let mut engine = Self::new_configured(match_id, seed, pack, decks, 0, 20)
            .map_err(|_| PuzzleSetupError::Decks)?;
        // Authored settled starts precede both players' most recent turn.
        // Ordinary new matches still leave the second player's first turn absent.
        let address = engine.state.active_flow_address();
        let turn = &mut engine
            .state
            .instances
            .get_mut(address.game)
            .ok_or(PuzzleSetupError::Decks)?
            .flows
            .get_mut(address.flow)
            .ok_or(PuzzleSetupError::Decks)?
            .turn;
        std::sync::Arc::make_mut(&mut turn.player_turn_starts).insert(PlayerId(2), Timestamp(0));
        engine.initial_state = super::share_state(engine.state.clone());
        let mut slots = [0_u32; 2];
        let origins = setup
            .cards
            .iter()
            .map(|card| {
                let slot = &mut slots[usize::try_from(card.owner.0 - 1).unwrap_or(0)];
                let origin = (card.owner, *slot);
                *slot += 1;
                origin
            })
            .collect::<Vec<_>>();
        let mut moves = Vec::new();
        for (card, origin) in setup.cards.iter().zip(&origins) {
            if card.zone == ZoneKind::Library {
                continue;
            }
            let object = origin_object(&engine, *origin)?;
            let role = if card.zone == ZoneKind::Battlefield {
                ObjectRole::Permanent(PermanentState {
                    base_controller: card.owner,
                    controlled_since: Timestamp(0),
                    tapped: card.tapped,
                    tap_state_epoch: engine.state.next_timestamp,
                    phased_out: false,
                    damage: DamageState {
                        marked: 0_i64.into(),
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: engine.state.next_timestamp,
                    last_declared_attacker_turn: None,
                })
            } else {
                ObjectRole::ZoneCard
            };
            let owner = (!matches!(card.zone, ZoneKind::Battlefield | ZoneKind::Exile))
                .then_some(card.owner);
            let mut request = ZoneChangeRequest::move_to(
                object,
                engine.state.active_game_id(),
                engine.location(card.zone, owner),
                RegionPlacement::Top,
                role,
            );
            if card.plus_one_counters != 0 {
                request = request.with_counters(std::collections::BTreeMap::from([(
                    PLUS_ONE_PLUS_ONE_COUNTER,
                    i64::from(card.plus_one_counters).into(),
                )]));
            }
            moves.push(request);
        }
        let mut events = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .zip(setup.life)
            .map(|(player, life)| MagicEventKind::LifeChanged {
                game: engine.state.active_game_id(),
                player,
                before: 20_i64.into(),
                after: life.into(),
            })
            .collect::<Vec<_>>();
        if !moves.is_empty() {
            let batch = engine
                .zone_batch(&moves)
                .map_err(|_| PuzzleSetupError::Zones)?;
            let successor = |index: usize| {
                let original = origin_object(&engine, origins[index])?;
                batch
                    .transitions
                    .iter()
                    .find(|transition| transition.old_object == original)
                    .and_then(|transition| transition.successors.first())
                    .map(|successor| successor.object.id)
                    .ok_or(PuzzleSetupError::Attachment)
            };
            let attachments = setup
                .cards
                .iter()
                .enumerate()
                .filter_map(|(index, card)| card.attached_to.map(|target| (index, target)))
                .map(|(aura, target)| Ok((successor(aura)?, successor(target)?)))
                .collect::<Result<Vec<_>, PuzzleSetupError>>()?;
            let attachment_events =
                super::aura_resolution::attachment_events(&engine, &attachments)
                    .map_err(|_| PuzzleSetupError::Attachment)?;
            events.push(MagicEventKind::ZoneChanged(batch));
            events.extend(attachment_events);
        }
        // Establish the complete authored position before state-based actions
        // can move an otherwise legal Aura to the graveyard as unattached.
        commit_setup(&mut engine, events)?;
        // A visible priority window needs a nonzero grant identity. The fixture
        // constructor begins at revision zero; publish the settled setup grant.
        let before = engine.active_flow().priority.clone();
        let after = crate::state::PriorityState::Window {
            holder: PlayerId(1),
            started_with: PlayerId(1),
            passed: Vec::new(),
            revision: vizier_core::StateRevision(
                engine
                    .state
                    .revision
                    .0
                    .checked_add(1)
                    .ok_or(PuzzleSetupError::Bounds)?,
            ),
        };
        let event = MagicEventKind::PriorityChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before,
            after,
        };
        commit_setup(&mut engine, vec![event])?;
        // Setup is the replay root, not a sequence of fictional casts/draws.
        engine.batches.clear();
        engine.idempotency.clear();
        engine.initial_state = crate::game::share_state(engine.state.clone());
        Ok(engine)
    }
}

fn origin_object(
    engine: &MagicEngine,
    origin: (PlayerId, u32),
) -> Result<ObjectId, PuzzleSetupError> {
    engine
        .state
        .objects()
        .iter()
        .map(|(id, _)| id)
        .find(|id| engine.deck_presentation_origin(*id) == Some(origin))
        .ok_or(PuzzleSetupError::Origin)
}

pub(in crate::game) const SETUP_RULE: RuleTag = RuleTag(103_001);

fn commit_setup(
    engine: &mut MagicEngine,
    events: Vec<MagicEventKind>,
) -> Result<(), PuzzleSetupError> {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(0),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: super::CommandOrigin::System,
    };
    match engine.commit(meta, RulesSource::Rule(SETUP_RULE), events) {
        // A commit may open a choice. Setup has no retained player command
        // to resume it. Check each boundary before issuing the setup grant
        // or making the position the replay root.
        MagicOutcome::Committed(_) if engine.pending_command_id().is_none() => Ok(()),
        _ => Err(PuzzleSetupError::Commit),
    }
}

fn validate(setup: &PuzzleSetup) -> Result<(), PuzzleSetupError> {
    if setup.cards.is_empty()
        || setup.cards.len() > 256
        || setup.life.iter().any(|n| *n <= 0 || *n > 1000)
    {
        return Err(PuzzleSetupError::Bounds);
    }
    for (index, card) in setup.cards.iter().enumerate() {
        if ![PlayerId(1), PlayerId(2)].contains(&card.owner)
            || ![
                ZoneKind::Battlefield,
                ZoneKind::Hand,
                ZoneKind::Library,
                ZoneKind::Graveyard,
                ZoneKind::Exile,
            ]
            .contains(&card.zone)
            || card.plus_one_counters > 1000
            || (card.zone != ZoneKind::Battlefield
                && (card.tapped || card.plus_one_counters != 0 || card.attached_to.is_some()))
            || card.attached_to.is_some_and(|target| {
                target == index
                    || setup
                        .cards
                        .get(target)
                        .is_none_or(|c| c.zone != ZoneKind::Battlefield)
            })
        {
            return Err(PuzzleSetupError::Card);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "puzzle_tests.rs"]
mod tests;
