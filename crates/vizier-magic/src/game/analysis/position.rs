use std::collections::{BTreeMap, BTreeSet};

use crate::CardPack;
use crate::game::blocking_predicates::{BlockerFacts, blocker_available, flying_allows_block};
use crate::game::{AnalysisCardSlot, AnalysisHandle, AnalysisIdentity, AnalysisPermanentFacts};

use super::{
    CombatAnalysisError, CombatAnalysisObservation, CombatAnalysisProfileId, CombatAnalysisReason,
    CombatBlockQuery, CombatQueryResult, MAX_COMBAT_ANALYSIS_CARDS, MAX_COMBAT_ANALYSIS_PERMANENTS,
    MAX_COMBAT_ANALYSIS_ZONES, profile,
};

/// Owns immutable public facts independently of a live engine. There is no
/// trusted state, RNG, event history, command executor or checkpoint interface.
#[derive(Debug)]
pub struct ObservedCombatPosition {
    pack: CardPack,
    profile: profile::PrintedCombatProfile,
    battlefield: BTreeMap<AnalysisHandle, AnalysisPermanentFacts>,
    observation: CombatAnalysisObservation,
}

impl ObservedCombatPosition {
    /// Validates a public restricted pool and imports only observation facts.
    ///
    /// # Errors
    /// Rejects incompatible pins, unsupported public profiles, malformed player
    /// references, duplicate handles, invalid definitions and excessive input.
    pub fn import(
        pack: CardPack,
        observation: CombatAnalysisObservation,
    ) -> Result<Self, CombatAnalysisError> {
        if observation.cardpack_hash != pack.canonical_hash() {
            return Err(CombatAnalysisError::CardpackMismatch);
        }
        if observation.profile != CombatAnalysisProfileId::PrintedCombatV1 {
            return Err(CombatAnalysisError::UnsupportedProfile);
        }
        let profile = profile::validate(&pack)?;
        validate_observation(&pack, &observation)?;
        let battlefield = observation
            .battlefield
            .iter()
            .map(|card| (card.handle, card.facts.clone()))
            .collect();
        Ok(Self {
            pack,
            profile,
            battlefield,
            observation,
        })
    }

    #[must_use]
    pub const fn observation(&self) -> &CombatAnalysisObservation {
        &self.observation
    }

    /// Pairwise eligibility on the current board, ignoring declaration timing,
    /// mandatory blocks, multiple-block assignments and future actions/draws.
    #[must_use]
    pub fn can_block(&self, query: CombatBlockQuery) -> CombatQueryResult {
        self.block_result(query)
            .map_or_else(CombatQueryResult::Indeterminate, CombatQueryResult::Exact)
    }

    fn block_result(&self, query: CombatBlockQuery) -> Result<bool, CombatAnalysisReason> {
        let blocker = self.facts(query.blocker)?;
        let attacker = self.facts(query.attacker)?;
        // Only two facts are ever asked of an identity here -- is it a
        // creature, and does it have a keyword -- and a token answers both
        // from its own definition. Collapsing the identity to a card first
        // is what used to turn a board with a token away.
        let (blocker_identity, attacker_identity) = (identity(blocker)?, identity(attacker)?);
        // The admitted public pool cannot produce type/keyword changes,
        // protection, unblockability, landwalk, fear or global restrictions.
        // Hidden zones therefore cannot influence any required blocking fact.
        Ok(blocker.controller != attacker.controller
            && !attacker.phased_out
            && self.is_creature(attacker_identity)
            && blocker_available(
                BlockerFacts {
                    controller: blocker.controller,
                    is_creature: self.is_creature(blocker_identity),
                    tapped: blocker.tapped,
                    phased_out: blocker.phased_out,
                },
                blocker.controller,
                || false,
            )
            && flying_allows_block(
                self.keyword(attacker_identity, self.profile.flying),
                || self.keyword(blocker_identity, self.profile.flying),
                || self.keyword(blocker_identity, self.profile.reach),
            ))
    }

    fn is_creature(&self, identity: PermanentIdentity) -> bool {
        match identity {
            PermanentIdentity::Card(id) => self.pack.is_creature(id),
            PermanentIdentity::Token(id) => self.pack.token_is_creature(id),
        }
    }

    fn keyword(
        &self,
        identity: PermanentIdentity,
        keyword: Option<vizier_content_magic::KeywordAbilityId>,
    ) -> bool {
        keyword.is_some_and(|keyword| match identity {
            PermanentIdentity::Card(id) => self
                .pack
                .get(id)
                .is_some_and(|card| card.keywords.contains(&keyword)),
            PermanentIdentity::Token(id) => self.pack.token_has_keyword_id(id, keyword),
        })
    }

    fn facts(
        &self,
        handle: AnalysisHandle,
    ) -> Result<&AnalysisPermanentFacts, CombatAnalysisReason> {
        self.battlefield
            .get(&handle)
            .ok_or(CombatAnalysisReason::InvalidHandle)
    }
}

/// What a permanent on an analysed board is, once it is known to be one of
/// the two things this analysis can read characteristics from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PermanentIdentity {
    Card(vizier_content_magic::CardDefId),
    Token(vizier_content_magic::TokenDefId),
}

fn identity(facts: &AnalysisPermanentFacts) -> Result<PermanentIdentity, CombatAnalysisReason> {
    if facts.face_down {
        return Err(CombatAnalysisReason::UnknownIdentity);
    }
    match facts.identity {
        AnalysisIdentity::Card(id) => Ok(PermanentIdentity::Card(id)),
        AnalysisIdentity::Token(id) => Ok(PermanentIdentity::Token(id)),
        AnalysisIdentity::Unknown => Err(CombatAnalysisReason::UnknownIdentity),
    }
}

pub(super) fn validate_observation(
    pack: &CardPack,
    observation: &CombatAnalysisObservation,
) -> Result<(), CombatAnalysisError> {
    if observation.battlefield.len() > MAX_COMBAT_ANALYSIS_PERMANENTS
        || observation.zones.len() > MAX_COMBAT_ANALYSIS_ZONES
        || observation
            .zones
            .iter()
            .map(|zone| zone.cards.len())
            .sum::<usize>()
            > MAX_COMBAT_ANALYSIS_CARDS
    {
        return Err(CombatAnalysisError::LimitExceeded);
    }
    let players: BTreeSet<_> = observation.players.iter().map(|player| player.id).collect();
    if players.len() != 2 || observation.players.len() != 2 || players.iter().any(|id| id.0 == 0) {
        return Err(CombatAnalysisError::InvalidPlayers);
    }
    if !players.contains(&observation.viewer) {
        return Err(CombatAnalysisError::InvalidViewer);
    }
    let mut handles = BTreeSet::new();
    for card in &observation.battlefield {
        handle(&mut handles, card.handle)?;
        let facts = &card.facts;
        if !players.contains(&facts.owner)
            || !players.contains(&facts.controller)
            || matches!(facts.identity, AnalysisIdentity::Card(id) if pack.get(id).is_none())
            || matches!(facts.identity, AnalysisIdentity::Token(id) if !pack.has_token(id))
            || facts.damage < 0
            || facts.counters.len() > 16
            || facts.counters.iter().any(|(_, amount)| *amount < 0)
            || facts.colors.len() > 6
        {
            return Err(CombatAnalysisError::InvalidFacts);
        }
    }
    for zone in &observation.zones {
        if zone.owner.is_some_and(|owner| !players.contains(&owner)) {
            return Err(CombatAnalysisError::InvalidPlayers);
        }
        for slot in &zone.cards {
            if let AnalysisCardSlot::Known(card) = slot {
                handle(&mut handles, card.handle)?;
                if !players.contains(&card.owner) || pack.get(card.definition).is_none() {
                    return Err(CombatAnalysisError::InvalidFacts);
                }
            }
        }
    }
    Ok(())
}

fn handle(
    handles: &mut BTreeSet<AnalysisHandle>,
    handle: AnalysisHandle,
) -> Result<(), CombatAnalysisError> {
    if handle.0 == 0 || !handles.insert(handle) {
        return Err(CombatAnalysisError::InvalidHandle);
    }
    Ok(())
}
