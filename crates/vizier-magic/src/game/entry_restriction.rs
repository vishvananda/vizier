use vizier_content_magic::{FaceDefId, PermanentType, StaticRestriction, StaticZones};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ProhibitedAct;

use super::EngineFault;
use super::evaluator::{PredicateInput, predicate_holds};
use super::query::RulesQuery;
use super::turn::LiveStaticRestriction;
use crate::state::{
    CopyState, ObjectReference, ObjectRole, ObjectState, ZoneChangeBatch, ZoneChangeRequest,
};

/// What live entry rules say about whether a permanent enters tapped
/// (rule 614.1d).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EntryTap {
    Neither,
    Tapped,
    Untapped,
}

impl EntryTap {
    /// Applies the rule to a base tapped state from intrinsic abilities or
    /// the moving instruction.
    pub(super) const fn apply(self, base: bool) -> bool {
        match self {
            Self::Neither => base,
            Self::Tapped => true,
            Self::Untapped => false,
        }
    }
}

/// The permanent that is about to enter.
#[derive(Clone, Copy)]
pub(super) enum Entrant<'a> {
    /// A move of an object to the battlefield.
    Move {
        object: ObjectId,
        copy: Option<&'a CopyState>,
        face: Option<FaceDefId>,
    },
    /// A planned move that says what enters, as a manifested card does.
    Planned(&'a ZoneChangeRequest),
    /// A planned new object: a token or a conjured card.
    Created(&'a ObjectState),
    /// The permanent that two exiled cards become when they leave exile.
    Melded {
        retirement: &'a ZoneChangeBatch,
        planned: &'a ObjectState,
    },
}

#[cfg(test)]
#[path = "entry_restriction_opponent_tests.rs"]
pub(super) mod opponent_tests;
#[cfg(test)]
#[path = "entry_restriction_root_maze_tests.rs"]
pub(super) mod root_maze_tests;

impl RulesQuery<'_> {
    pub(super) fn lands_can_enter_battlefield(&self) -> Result<bool, EngineFault> {
        Ok(!self.has_live_static_restriction(&StaticRestriction::LandsCantEnterBattlefield)?)
    }

    pub(super) fn battlefield_entry_prohibited(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
        face: Option<FaceDefId>,
    ) -> Result<bool, EngineFault> {
        if self.entry_from_zone_prohibited(object)?
            || (entering_copy.is_none() && self.entrant_is_no_permanent_card(object, face))
        {
            return Ok(true);
        }
        if self.lands_can_enter_battlefield()? {
            return Ok(false);
        }
        let Some(land) = self
            .pack
            .catalog()
            .registries
            .card_types
            .id_for(PermanentType::Land.oracle_name())
        else {
            return Ok(false);
        };
        Ok(self
            .prospective_permanent_types(object, controller, entering_copy, face)?
            .card_types
            .contains(&land))
    }

    /// An instant or sorcery card stays where it is (rules 304.4, 307.4 and
    /// 400.4a). The face that would enter decides. A card that is turned face
    /// down on the battlefield can be one, but its exiled or returned card is
    /// read face up.
    fn entrant_is_no_permanent_card(&self, object: ObjectId, face: Option<FaceDefId>) -> bool {
        let Some(card) = self
            .object(object)
            .filter(|state| !matches!(state.role, ObjectRole::Spell(_)))
            .and_then(|state| state.representation.card_like())
        else {
            return false;
        };
        let catalog = self.pack.catalog();
        let Some(entering) = catalog.face(face.unwrap_or(card.face.face)) else {
            return false;
        };
        ["Instant", "Sorcery"].iter().any(|name| {
            catalog
                .registries
                .card_types
                .id_for(name)
                .is_some_and(|kind| entering.type_line.card_types.contains(&kind))
        })
    }

    /// "Creature cards in graveyards can't enter the battlefield." The rule
    /// describes the card where it is, so the card is read and not the
    /// permanent that it would become (rule 101.2). The live rules are read
    /// once, and only a rule of the card's zone reads the card.
    fn entry_from_zone_prohibited(&self, object: ObjectId) -> Result<bool, EngineFault> {
        let Some(zone) = self
            .object(object)
            .and_then(|card| crate::state::static_zone_of(self.magic_state(), card))
        else {
            return Ok(false);
        };
        let bit = [
            (StaticZones::GRAVEYARD, ProhibitedAct::FROM_GRAVEYARD),
            (StaticZones::LIBRARY, ProhibitedAct::FROM_LIBRARY),
            (StaticZones::EXILE, ProhibitedAct::FROM_EXILE),
            (StaticZones::HAND, ProhibitedAct::FROM_HAND),
        ]
        .into_iter()
        .find_map(|(named, bit)| (named == zone).then_some(bit));
        let Some(bit) = bit else {
            return Ok(false);
        };
        for live in self.live_static_restrictions()?.iter() {
            let StaticRestriction::Prohibition {
                act: ProhibitedAct::EnterBattlefieldFrom(zones),
                predicate,
                ..
            } = &live.restriction
            else {
                continue;
            };
            if zones & bit != 0
                && (predicate.is_none() || self.entrant_is_described(live, object)?)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    #[cfg(test)]
    pub(super) fn permanent_types_enter_tapped(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
    ) -> Result<bool, EngineFault> {
        self.permanent_types_enter_tapped_selected_face(object, controller, entering_copy, None)
    }

    pub(super) fn entry_tap_selected_face(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
        selected_face: Option<vizier_content_magic::FaceDefId>,
    ) -> Result<EntryTap, EngineFault> {
        self.entry_tap_by_rule(
            controller,
            Entrant::Move {
                object,
                copy: entering_copy,
                face: selected_face,
            },
        )
    }

    #[cfg(test)]
    pub(super) fn permanent_types_enter_tapped_selected_face(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
        selected_face: Option<vizier_content_magic::FaceDefId>,
    ) -> Result<bool, EngineFault> {
        Ok(
            self.entry_tap_selected_face(object, controller, entering_copy, selected_face)?
                == EntryTap::Tapped,
        )
    }

    /// Whether a live rule makes this entering permanent enter tapped (rules
    /// 614.1d and 614.12).
    #[cfg(test)]
    #[expect(
        dead_code,
        reason = "retained for unit tests asserting tapped-entry queries"
    )]
    pub(super) fn enters_tapped_by_rule(
        &self,
        controller: PlayerId,
        entrant: Entrant<'_>,
    ) -> Result<bool, EngineFault> {
        Ok(self.entry_tap_by_rule(controller, entrant)? == EntryTap::Tapped)
    }

    /// What live rules say about whether this permanent enters tapped or
    /// untapped (rules 614.1d and 614.12). The rules are read once, and the
    /// permanent is previewed once for all of them. When both a static tapped
    /// rule and a static untapped rule apply, untapped is returned last.
    pub(super) fn entry_tap_by_rule(
        &self,
        controller: PlayerId,
        entrant: Entrant<'_>,
    ) -> Result<EntryTap, EngineFault> {
        self.entry_tap_of_rules(controller, entrant, true)
    }

    /// Whether a rule says untapped about a permanent that something else says
    /// tapped about: a rule, or its own abilities as `own_tapped` reads them.
    /// Its controller then chooses which applies last (rule 616.1e).
    pub(super) fn entry_tap_order_open(
        &self,
        controller: PlayerId,
        entrant: Entrant<'_>,
        own_tapped: impl FnOnce() -> Result<bool, EngineFault>,
    ) -> Result<bool, EngineFault> {
        Ok(
            self.entry_tap_by_rule(controller, entrant)? == EntryTap::Untapped
                && (own_tapped()?
                    || self.entry_tap_of_rules(controller, entrant, false)? == EntryTap::Tapped),
        )
    }

    /// The rules that say tapped, and with `with_untapped` those that say
    /// untapped, which then answer first.
    fn entry_tap_of_rules(
        &self,
        controller: PlayerId,
        entrant: Entrant<'_>,
        with_untapped: bool,
    ) -> Result<EntryTap, EngineFault> {
        let restrictions = self.live_static_restrictions()?;
        let mut any_tapped = false;
        let mut asked = Vec::new();
        for live in restrictions.iter() {
            if live.restriction == StaticRestriction::PermanentsEnterTapped {
                any_tapped = true;
                continue;
            }
            if let StaticRestriction::Prohibition { act, predicate, .. } = &live.restriction
                && let Some((untapped, opponents_only, controller_only)) = entry_act(*act)
            {
                if untapped && !with_untapped {
                    continue;
                }
                if opponents_only
                    && !self.opponent_of_rule(live.fixed_player, live.source, controller)?
                {
                    continue;
                }
                if controller_only
                    && self.rule_player(live.fixed_player, live.source)? != Some(controller)
                {
                    continue;
                }
                if predicate.is_none() {
                    if untapped {
                        return Ok(EntryTap::Untapped);
                    }
                    any_tapped = true;
                    continue;
                }
                if !any_tapped || untapped {
                    asked.push((live, untapped));
                }
                continue;
            }
            let opponents_only = if matches!(
                live.restriction,
                StaticRestriction::OpponentsPermanentTypesEnterTapped { .. }
            ) {
                true
            } else if matches!(
                live.restriction,
                StaticRestriction::PermanentTypesEnterTapped { .. }
            ) {
                false
            } else {
                continue;
            };
            if opponents_only
                && !self.opponent_of_rule(live.fixed_player, live.source, controller)?
            {
                continue;
            }
            if !any_tapped {
                asked.push((live, false));
            }
        }
        if asked.is_empty() {
            return Ok(if any_tapped {
                EntryTap::Tapped
            } else {
                EntryTap::Neither
            });
        }
        self.with_entrant(controller, entrant, |preview, id| {
            let mut tapped = any_tapped;
            for (live, untapped) in &asked {
                if (!tapped || *untapped) && preview.entrant_is_described(live, id)? {
                    if *untapped {
                        return Ok(EntryTap::Untapped);
                    }
                    tapped = true;
                }
            }
            Ok(if tapped {
                EntryTap::Tapped
            } else {
                EntryTap::Neither
            })
        })
    }

    /// Whether a live rule exiles this permanent instead of its uncast entry
    /// (rules 614.1a and 614.12). The rules are read once, and the permanent
    /// is previewed only where such a rule is live.
    pub(super) fn uncast_entry_exiled(
        &self,
        controller: PlayerId,
        entrant: Entrant<'_>,
    ) -> Result<bool, EngineFault> {
        let restrictions = self.live_static_restrictions()?;
        let asked = restrictions
            .iter()
            .filter(|live| {
                matches!(
                    live.restriction,
                    StaticRestriction::Prohibition {
                        act: ProhibitedAct::EntersUncastExiled,
                        ..
                    }
                )
            })
            .collect::<Vec<_>>();
        if asked.is_empty() {
            return Ok(false);
        }
        self.with_entrant(controller, entrant, |preview, id| {
            for live in &asked {
                if matches!(
                    live.restriction,
                    StaticRestriction::Prohibition {
                        predicate: None,
                        ..
                    }
                ) || preview.entrant_is_described(live, id)?
                {
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }

    /// Whether the permanents that one entry rule names hold the entrant.
    fn entrant_is_described(
        &self,
        live: &LiveStaticRestriction,
        entrant: ObjectId,
    ) -> Result<bool, EngineFault> {
        let type_registry = &self.pack.catalog().registries.card_types;
        if let StaticRestriction::PermanentTypesEnterTapped { permanent_types }
        | StaticRestriction::OpponentsPermanentTypesEnterTapped { permanent_types } =
            &live.restriction
        {
            let type_line = self
                .current_characteristics(entrant)
                .map_err(|_| EngineFault::Characteristics)?
                .type_line;
            return Ok(permanent_types.iter().any(|permanent_type| {
                type_registry
                    .id_for(permanent_type.oracle_name())
                    .is_some_and(|id| type_line.card_types.contains(&id))
            }));
        }
        let StaticRestriction::Prohibition {
            predicate: Some(predicate),
            words,
            ..
        } = &live.restriction
        else {
            return Err(EngineFault::AbilityDefinition);
        };
        let source = ObjectReference::Live(live.source);
        let mut inputs = words
            .iter()
            .map(|word| PredicateInput::SubtypeName(word))
            .collect::<Vec<_>>();
        inputs.push(PredicateInput::Object(&source));
        predicate_holds(
            self,
            &ObjectReference::Live(entrant),
            predicate,
            &inputs,
            &[],
        )
        .map_err(|_| EngineFault::Characteristics)
    }

    /// The player that a rule means by "you": the player that a resolution
    /// fixed, or else the controller of the rule's source.
    fn rule_player(
        &self,
        fixed: Option<PlayerId>,
        source: ObjectId,
    ) -> Result<Option<PlayerId>, EngineFault> {
        match fixed {
            Some(you) => Ok(Some(you)),
            None => self
                .current_controller(source)
                .map_err(|_| EngineFault::Characteristics),
        }
    }

    /// Whether `player` is an opponent of the player that a rule means by
    /// "you".
    fn opponent_of_rule(
        &self,
        fixed: Option<PlayerId>,
        source: ObjectId,
        player: PlayerId,
    ) -> Result<bool, EngineFault> {
        Ok(self
            .rule_player(fixed, source)?
            .is_some_and(|you| you != player))
    }
}

/// Returns `(untapped, opponents_only, controller_only)` for an entry tap rule.
const fn entry_act(act: ProhibitedAct) -> Option<(bool, bool, bool)> {
    match act {
        ProhibitedAct::EntersUntapped => Some((false, false, false)),
        ProhibitedAct::EntersUntappedUnderOpponent => Some((false, true, false)),
        ProhibitedAct::EntersUntappedUnderController => Some((false, false, true)),
        ProhibitedAct::EntersTapped => Some((true, false, false)),
        ProhibitedAct::EntersTappedUnderOpponent => Some((true, true, false)),
        ProhibitedAct::EntersTappedUnderController => Some((true, false, true)),
        ProhibitedAct::BlockAffected
        | ProhibitedAct::CastSpell(_)
        | ProhibitedAct::GainLife(_)
        | ProhibitedAct::LoseLife(_)
        | ProhibitedAct::ChangeLife(_)
        | ProhibitedAct::LoseGame(_)
        | ProhibitedAct::WinGame(_)
        | ProhibitedAct::Block
        | ProhibitedAct::CastSpellOutsideSorceryTiming(_)
        | ProhibitedAct::CastSpellOutsideOwnTurn(_)
        | ProhibitedAct::Activate(..)
        | ProhibitedAct::PlayLand(_)
        | ProhibitedAct::Crew
        | ProhibitedAct::BlockByAffected
        | ProhibitedAct::DragsAttackers
        | ProhibitedAct::AttackNeedsCompanion
        | ProhibitedAct::BlockNeedsCompanion
        | ProhibitedAct::UntapStep
        | ProhibitedAct::CounterSpell(_)
        | ProhibitedAct::LiftActivationLimit(..)
        | ProhibitedAct::CastAnotherSpell(_)
        | ProhibitedAct::Live(..)
        | ProhibitedAct::Tax(..)
        | ProhibitedAct::LegendRule
        | ProhibitedAct::DamageRemoval
        | ProhibitedAct::IgnoredHexproof
        | ProhibitedAct::EvasionOfRecipient(_)
        | ProhibitedAct::EvasionAgainstRecipient(_)
        | ProhibitedAct::UntapInOtherSteps
        | ProhibitedAct::RequireBlockBy { .. }
        | ProhibitedAct::ByPlayer(_)
        | ProhibitedAct::BeTargeted(_)
        | ProhibitedAct::Change(_)
        | ProhibitedAct::RequireTwoBlockers
        | ProhibitedAct::AttackedAtMost(_)
        | ProhibitedAct::DeclaredAtMost(_)
        | ProhibitedAct::MayExert
        | ProhibitedAct::DemandsAttack { .. }
        | ProhibitedAct::PaysWithToughness(_)
        | ProhibitedAct::SpendAsAny(..)
        | ProhibitedAct::ReplaceCount
        | ProhibitedAct::TargetedInGraveyards
        | ProhibitedAct::KeptFromColoredSpells { .. }
        | ProhibitedAct::DamageUnpreventable { .. }
        | ProhibitedAct::ReceiveCounters(_)
        | ProhibitedAct::KeepsCounters(_)
        | ProhibitedAct::GetCounters(_)
        | ProhibitedAct::GetPoisonCounters(_)
        | ProhibitedAct::Draw(_)
        | ProhibitedAct::SearchLibraries(_)
        | ProhibitedAct::MadeToSacrifice(_)
        | ProhibitedAct::MadeToDiscard(_)
        | ProhibitedAct::PayLifeForSpell(_)
        | ProhibitedAct::PayLifeForAbility(_)
        | ProhibitedAct::PayLifeForNonManaAbility(_)
        | ProhibitedAct::SacrificeForSpell(_)
        | ProhibitedAct::SacrificeForAbility(_)
        | ProhibitedAct::HaveKeyword(_)
        | ProhibitedAct::AttachOnlyTo
        | ProhibitedAct::EnterBattlefieldFrom(_)
        | ProhibitedAct::EntersUncastExiled
        | ProhibitedAct::CountsAsNamed => None,
    }
}
