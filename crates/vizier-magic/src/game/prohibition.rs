//! Answers the described prohibitions (rule 101.2) of permanents and of
//! resolved effects. Each question reads the live rules once, so its work is
//! linear in their number.
//! A spell filter visits each of its atoms once for each face that it reads.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    ActivationDefinition, ActivationSourceDisposition, CardDefId, FaceDefId, ManaSymbol,
    StaticRestriction,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActivationAllowance, ActivationClass, EntryValueKind, ObjectPredicate, ProhibitedAct,
    ProhibitedPlayers,
};

use super::cost_spell_filter::AsCast;
use super::evaluator::{PredicateInput, predicate_holds};
use super::in_flight::InFlightSubject;
use super::query::RulesQuery;
use super::turn::LiveStaticRestriction;
use super::{EngineFault, MagicEngine};
use crate::state::{CopiableValues, ObjectReference, ObjectRole};

/// An act of a player that a rule can prohibit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PlayerAct {
    GainLife,
    LoseLife,
    LoseGame,
    WinGame,
    /// Getting counters that are not poison counters.
    GetCounters,
    /// Getting poison counters.
    GetPoisonCounters,
    /// Drawing a card.
    Draw,
    /// Sacrificing because of an opponent's spell or ability.
    MadeToSacrifice,
    /// Discarding because of an opponent's spell or ability.
    MadeToDiscard,
    /// Paying life for a cost of this kind.
    PayLife(CostUse),
    /// Searching a library.
    SearchLibraries,
}

/// What a cost that a player pays is a cost of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CostUse {
    Spell,
    Ability,
    ManaAbility,
}

/// Whether a live rule about these players names `player`.
pub(super) fn binds(
    query: RulesQuery<'_>,
    live: &LiveStaticRestriction,
    players: ProhibitedPlayers,
    player: PlayerId,
) -> bool {
    match players {
        ProhibitedPlayers::EachPlayer => true,
        ProhibitedPlayers::Controller => live.you(query) == Some(player),
        ProhibitedPlayers::Opponents => live
            .you(query)
            .is_some_and(|you| query.players_are_opponents(you, player)),
        ProhibitedPlayers::EnchantedPlayer => query.attached_player(live.source) == Some(player),
        ProhibitedPlayers::DefendingPlayer => query.defending_player(live.source) == Some(player),
        ProhibitedPlayers::NotActive => query.active_player() != Some(player),
    }
}

/// The players a restriction forbids this act, if it is about this act.
fn forbidden(restriction: &StaticRestriction, act: PlayerAct) -> Option<ProhibitedPlayers> {
    if act == PlayerAct::GainLife && *restriction == StaticRestriction::PlayersCantGainLife {
        return Some(ProhibitedPlayers::EachPlayer);
    }
    let StaticRestriction::Prohibition {
        act: prohibited, ..
    } = restriction
    else {
        return None;
    };
    match *prohibited {
        ProhibitedAct::GainLife(players) => (act == PlayerAct::GainLife).then_some(players),
        ProhibitedAct::LoseLife(players) => (act == PlayerAct::LoseLife).then_some(players),
        ProhibitedAct::ChangeLife(players) => {
            matches!(act, PlayerAct::GainLife | PlayerAct::LoseLife).then_some(players)
        }
        ProhibitedAct::LoseGame(players) => (act == PlayerAct::LoseGame).then_some(players),
        ProhibitedAct::WinGame(players) => (act == PlayerAct::WinGame).then_some(players),
        // A rule about each kind of counter covers poison counters too.
        ProhibitedAct::GetCounters(players) => {
            matches!(act, PlayerAct::GetCounters | PlayerAct::GetPoisonCounters).then_some(players)
        }
        ProhibitedAct::GetPoisonCounters(players) => {
            (act == PlayerAct::GetPoisonCounters).then_some(players)
        }
        ProhibitedAct::Draw(players) => (act == PlayerAct::Draw).then_some(players),
        ProhibitedAct::MadeToSacrifice(players) => {
            (act == PlayerAct::MadeToSacrifice).then_some(players)
        }
        ProhibitedAct::MadeToDiscard(players) => {
            (act == PlayerAct::MadeToDiscard).then_some(players)
        }
        ProhibitedAct::PayLifeForSpell(players) => {
            (act == PlayerAct::PayLife(CostUse::Spell)).then_some(players)
        }
        ProhibitedAct::PayLifeForAbility(players) => matches!(
            act,
            PlayerAct::PayLife(CostUse::Ability | CostUse::ManaAbility)
        )
        .then_some(players),
        ProhibitedAct::PayLifeForNonManaAbility(players) => {
            (act == PlayerAct::PayLife(CostUse::Ability)).then_some(players)
        }
        ProhibitedAct::SearchLibraries(players) => {
            (act == PlayerAct::SearchLibraries).then_some(players)
        }
        ProhibitedAct::BlockAffected
        | ProhibitedAct::Block
        | ProhibitedAct::ByPlayer(_)
        | ProhibitedAct::BeTargeted(_)
        | ProhibitedAct::RequireBlockBy { .. }
        | ProhibitedAct::BlockByAffected
        | ProhibitedAct::DragsAttackers
        | ProhibitedAct::AttackNeedsCompanion
        | ProhibitedAct::BlockNeedsCompanion
        | ProhibitedAct::UntapStep
        | ProhibitedAct::EntersUntapped
        | ProhibitedAct::EntersUntappedUnderOpponent
        | ProhibitedAct::EntersUntappedUnderController
        | ProhibitedAct::EntersTapped
        | ProhibitedAct::EntersTappedUnderOpponent
        | ProhibitedAct::EntersTappedUnderController
        | ProhibitedAct::EntersUncastExiled
        | ProhibitedAct::CountsAsNamed
        | ProhibitedAct::CounterSpell(_)
        | ProhibitedAct::CastSpell(_)
        | ProhibitedAct::CastAnotherSpell(_)
        | ProhibitedAct::CastSpellOutsideSorceryTiming(_)
        | ProhibitedAct::CastSpellOutsideOwnTurn(_)
        | ProhibitedAct::Activate(..)
        | ProhibitedAct::PlayLand(_)
        | ProhibitedAct::LiftActivationLimit(..)
        | ProhibitedAct::Crew
        | ProhibitedAct::Live(..)
        | ProhibitedAct::Tax(..)
        | ProhibitedAct::LegendRule
        | ProhibitedAct::DamageRemoval
        | ProhibitedAct::IgnoredHexproof
        | ProhibitedAct::EvasionOfRecipient(_)
        | ProhibitedAct::EvasionAgainstRecipient(_)
        | ProhibitedAct::UntapInOtherSteps
        | ProhibitedAct::Change(_)
        | ProhibitedAct::PaysWithToughness(_)
        | ProhibitedAct::SpendAsAny(..)
        | ProhibitedAct::RequireTwoBlockers
        | ProhibitedAct::AttackedAtMost(_)
        | ProhibitedAct::DeclaredAtMost(_)
        | ProhibitedAct::ReplaceCount
        | ProhibitedAct::MayExert
        | ProhibitedAct::DemandsAttack { .. }
        | ProhibitedAct::TargetedInGraveyards
        | ProhibitedAct::KeptFromColoredSpells { .. }
        | ProhibitedAct::DamageUnpreventable { .. }
        | ProhibitedAct::ReceiveCounters(_)
        | ProhibitedAct::KeepsCounters(_)
        | ProhibitedAct::SacrificeForSpell(_)
        | ProhibitedAct::SacrificeForAbility(_)
        | ProhibitedAct::HaveKeyword(_)
        | ProhibitedAct::AttachOnlyTo
        | ProhibitedAct::EnterBattlefieldFrom(_) => None,
    }
}

/// Whether a rule about this class of abilities covers this one. Without an
/// ability, the question is whether it covers each ability.
fn class_covers(class: ActivationClass, ability: Option<&ActivationDefinition>) -> bool {
    let Some(ability) = ability else {
        return class == ActivationClass::All;
    };
    match class {
        ActivationClass::All => true,
        ActivationClass::NonMana => !ability.is_mana_ability,
        ActivationClass::Loyalty => ability.loyalty_cost.is_some(),
        ActivationClass::NeitherManaNorLoyalty => {
            !ability.is_mana_ability && ability.loyalty_cost.is_none()
        }
        ActivationClass::Cycling => {
            ability.source_disposition == ActivationSourceDisposition::Cycle
        }
        ActivationClass::TapSymbol => ability.taps_source,
    }
}

/// Whether a description of the source of an ability also means cards that
/// are not permanents. A description by a card type means permanents (rule
/// 109.2). "Sources with the chosen name" says no zone and no type.
pub(super) fn names_any_zone(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::ChosenBySource {
            kind: EntryValueKind::CardName(_),
            ..
        } | ObjectPredicate::CardName(_)
    )
}

/// Whether a rule of `live` that names players and reads this predicate is
/// about an ability of `source`. A described source is a permanent (rule
/// 109.2). `unreadable` answers for a predicate that cannot be read: a
/// prohibition forbids, and a lifted limit lifts nothing.
fn describes_source(
    engine: &MagicEngine,
    live: &LiveStaticRestriction,
    source: ObjectId,
    unreadable: bool,
) -> bool {
    let StaticRestriction::Prohibition {
        predicate, words, ..
    } = &live.restriction
    else {
        return false;
    };
    let Some(predicate) = predicate else {
        return true;
    };
    let query = engine.rules_query();
    if !names_any_zone(predicate)
        && !matches!(
            query.object(source).map(|object| &object.role),
            Some(ObjectRole::Permanent(_))
        )
    {
        return false;
    }
    let rule_source = ObjectReference::Live(live.source);
    let mut inputs = words
        .iter()
        .map(|word| PredicateInput::SubtypeName(word))
        .collect::<Vec<_>>();
    // A rule of a resolved effect reads nothing of its source.
    let substitutions = if live.fixed_player.is_some() {
        Vec::new()
    } else {
        let Ok(values) = engine.current_characteristics_shared(live.source) else {
            return unreadable;
        };
        inputs.push(PredicateInput::Object(&rule_source));
        values.text_substitutions.clone()
    };
    predicate_holds(
        &query,
        &ObjectReference::Live(source),
        predicate,
        &inputs,
        &substitutions,
    )
    .unwrap_or(unreadable)
}

impl MagicEngine {
    /// What paying for `subject` pays. `None` is a payment that a resolving
    /// spell or ability asks for, or one that casts and activates nothing.
    fn cost_use(&self, subject: InFlightSubject) -> Option<CostUse> {
        use InFlightSubject as Subject;
        match subject {
            Subject::Cast(_) | Subject::CastBack(_) => Some(CostUse::Spell),
            Subject::ActivatedAbility(_) => Some(
                if self
                    .ability_for_subject(subject)
                    .and_then(|ability| ability.activation.as_ref())
                    .is_some_and(|activation| activation.is_mana_ability)
                {
                    CostUse::ManaAbility
                } else {
                    CostUse::Ability
                },
            ),
            Subject::PlayLand(_)
            | Subject::ResolutionAbility(_)
            | Subject::ResolutionSpell(_)
            | Subject::ReturnEntry(_)
            | Subject::SpecialAction(_)
            | Subject::TurnUntap(_)
            | Subject::CombatDamage
            | Subject::CombatDamageAssignment
            | Subject::CombatDeclaration
            | Subject::TurnBoundary
            | Subject::TriggerPlacement(_)
            | Subject::OpeningHand => None,
        }
    }

    /// Whether `player` can pay `cost` life for `subject` (rules 101.2 and
    /// 119.4). A payment of zero life is always possible (rule 119.4b).
    pub(super) fn can_pay_subject_life(
        &self,
        player: PlayerId,
        cost: u64,
        subject: InFlightSubject,
    ) -> bool {
        super::life_paid_mana::can_pay_life(self.rules_query(), player, cost)
            && (cost == 0
                || self.cost_use(subject).is_none_or(|used| {
                    !player_prohibited(self.rules_query(), player, PlayerAct::PayLife(used))
                        .unwrap_or(true)
                }))
    }

    /// Whether a rule keeps `player` from paying the life or the sacrifice of
    /// its source that this mana ability asks for.
    pub(super) fn mana_cost_prohibited(
        &self,
        player: PlayerId,
        source: ObjectId,
        ordinal: u32,
        ability: &vizier_content_magic::AbilityDefinition,
    ) -> bool {
        (super::effective_mana::flat_source_life_cost(ability).is_some_and(|life| life > 0)
            && player_prohibited(
                self.rules_query(),
                player,
                PlayerAct::PayLife(CostUse::ManaAbility),
            )
            .unwrap_or(true))
            || (ability.activation.as_ref().is_some_and(|cost| {
                cost.source_disposition
                    == vizier_content_magic::ActivationSourceDisposition::Sacrifice
            }) && self.cost_sacrifice_prohibited(
                player,
                InFlightSubject::ActivatedAbility(super::AbilityActivation {
                    source,
                    ability_ordinal: ordinal,
                }),
                source,
            ))
    }

    /// Whether a rule keeps `player` from sacrificing `object` to pay for
    /// `subject` (rules 101.2 and 701.21a). Work: one test for each rule of
    /// this act.
    pub(super) fn cost_sacrifice_prohibited(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        object: ObjectId,
    ) -> bool {
        self.cost_use(subject)
            .is_some_and(|used| self.sacrifice_prohibited_for(player, used, object))
    }

    /// Whether `player` can sacrifice `object` as a cost of a spell, for the
    /// costs that have their own test of what pays them.
    pub(super) fn spell_can_sacrifice(&self, player: PlayerId, object: ObjectId) -> bool {
        super::forbidden_change::can_be_sacrificed(self.rules_query(), object)
            && !self.sacrifice_prohibited_for(player, CostUse::Spell, object)
    }

    fn sacrifice_prohibited_for(&self, player: PlayerId, used: CostUse, object: ObjectId) -> bool {
        let Ok(rules) = self.live_static_restrictions() else {
            return true;
        };
        rules.iter().any(|live| {
            let StaticRestriction::Prohibition { act, .. } = live.restriction else {
                return false;
            };
            let players = if let ProhibitedAct::SacrificeForSpell(players) = act
                && used == CostUse::Spell
            {
                players
            } else if let ProhibitedAct::SacrificeForAbility(players) = act
                && used != CostUse::Spell
            {
                players
            } else {
                return false;
            };
            binds(self.rules_query(), live, players, player)
                && describes_source(self, live, object, true)
        })
    }

    /// The permissions to spend mana as any kind that cover what `player`
    /// pays for `subject` (rule 609.4b): one `true` for each that covers
    /// every type, `false` for each that covers every color. Work: one
    /// evaluation for each rule of this act.
    pub(super) fn described_spend_as_any(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
    ) -> Vec<bool> {
        let Ok(rules) = self.live_static_restrictions() else {
            return Vec::new();
        };
        let query = self.rules_query();
        rules
            .iter()
            .filter_map(|live| {
                let StaticRestriction::Prohibition {
                    act: ProhibitedAct::SpendAsAny(scope, players),
                    predicate,
                    words,
                } = &live.restriction
                else {
                    return None;
                };
                if !binds(query, live, *players, player) {
                    return None;
                }
                let covers = match subject {
                    InFlightSubject::ActivatedAbility(activation) => {
                        scope.abilities && describes_source(self, live, activation.source, false)
                    }
                    InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) => {
                        !scope.abilities
                            && predicate.as_ref().is_none_or(|predicate| {
                                let Ok(characteristics) = self.current_characteristics(object)
                                else {
                                    return false;
                                };
                                super::cost_spell_filter::announced(
                                    query,
                                    object,
                                    super::cost_spell_filter::chosen_face(self, subject, object),
                                    &characteristics,
                                    &std::collections::BTreeMap::new(),
                                )
                                .and_then(|spell| {
                                    spell.satisfies_live(query, live, predicate, words)
                                })
                                .unwrap_or(false)
                            })
                    }
                    // A payment of a resolving object or of a turn action
                    // casts no spell and activates no ability.
                    InFlightSubject::PlayLand(_)
                    | InFlightSubject::ReturnEntry(_)
                    | InFlightSubject::ResolutionAbility(_)
                    | InFlightSubject::ResolutionSpell(_)
                    | InFlightSubject::SpecialAction(_)
                    | InFlightSubject::TurnUntap(_)
                    | InFlightSubject::CombatDamage
                    | InFlightSubject::CombatDamageAssignment
                    | InFlightSubject::CombatDeclaration
                    | InFlightSubject::TurnBoundary
                    | InFlightSubject::TriggerPlacement(_)
                    | InFlightSubject::OpeningHand => false,
                };
                covers.then_some(scope.types)
            })
            .collect()
    }

    /// Whether a described prohibition forbids `player` to activate this
    /// ability of `source` (rules 101.2 and 602.5). Without an ability, the
    /// question is about each ability of the source. It reads the rules of
    /// the source and each live static rule once.
    pub(super) fn activation_described_prohibited(
        &self,
        player: PlayerId,
        source: ObjectId,
        ability: Option<&ActivationDefinition>,
    ) -> bool {
        self.live_static_restrictions().map_or(true, |rules| {
            self.activation_prohibited_under(&rules, player, source, ability)
        })
    }

    /// The same question under rules that the caller read once for all its
    /// sources. A checked engine derives the live rules again on each read,
    /// so a read for each source is quadratic.
    pub(super) fn activation_prohibited_under(
        &self,
        rules: &[LiveStaticRestriction],
        player: PlayerId,
        source: ObjectId,
        ability: Option<&ActivationDefinition>,
    ) -> bool {
        let of_source = self
            .static_restrictions_for_player(source, Some(player))
            .is_none_or(|restrictions| {
                restrictions.iter().any(|restriction| {
                    matches!(
                        restriction,
                        StaticRestriction::Prohibition {
                            act: ProhibitedAct::Activate(class, None),
                            ..
                        } if class_covers(*class, ability)
                    )
                })
            });
        of_source
            || rules.iter().any(|live| {
                matches!(
                    live.restriction,
                    StaticRestriction::Prohibition {
                        act: ProhibitedAct::Activate(class, Some(players)),
                        ..
                    } if class_covers(class, ability)
                        && binds(self.rules_query(), live, players, player)
                ) && describes_source(self, live, source, true)
            })
    }

    /// Whether a rule lets `player` go beyond one limit on the activation of
    /// an ability of `source`, which that player controls.
    pub(super) fn activation_limit_lifted(
        &self,
        player: PlayerId,
        source: ObjectId,
        allowance: ActivationAllowance,
    ) -> bool {
        self.live_static_restrictions().is_ok_and(|rules| {
            self.activation_limit_lifted_under(&rules, player, source, allowance)
        })
    }

    /// The same question under rules that the caller read once. It reads each
    /// rule once.
    pub(super) fn activation_limit_lifted_under(
        &self,
        rules: &[LiveStaticRestriction],
        player: PlayerId,
        source: ObjectId,
        allowance: ActivationAllowance,
    ) -> bool {
        self.controller(source) == Some(player)
            && rules
                .iter()
                .any(|live| self.lifts_limit(live, player, source, allowance))
    }

    /// The number of rules that each lift the limit once more (rules that add
    /// uses, unlike a permission, add up).
    pub(super) fn activation_limit_lift_count(
        &self,
        player: PlayerId,
        source: ObjectId,
        allowance: ActivationAllowance,
    ) -> u32 {
        if self.controller(source) != Some(player) {
            return 0;
        }
        self.live_static_restrictions().map_or(0, |rules| {
            let lifting = rules
                .iter()
                .filter(|live| self.lifts_limit(live, player, source, allowance))
                .count();
            u32::try_from(lifting).unwrap_or(u32::MAX)
        })
    }

    fn lifts_limit(
        &self,
        live: &LiveStaticRestriction,
        player: PlayerId,
        source: ObjectId,
        allowance: ActivationAllowance,
    ) -> bool {
        matches!(
            live.restriction,
            StaticRestriction::Prohibition {
                act: ProhibitedAct::LiftActivationLimit(lifted, players),
                ..
            } if lifted == allowance && binds(self.rules_query(), live, players, player)
        ) && describes_source(self, live, source, false)
    }

    /// Whether a prohibition forbids `player` to play any land.
    pub(super) fn land_play_prohibited(&self, player: PlayerId) -> bool {
        let Ok(rules) = self.live_static_restrictions() else {
            return true;
        };
        rules.iter().any(|live| {
            matches!(
                live.restriction,
                StaticRestriction::Prohibition {
                    act: ProhibitedAct::PlayLand(players),
                    predicate: None,
                    ..
                } if binds(self.rules_query(), live, players, player)
            )
        })
    }

    /// Whether a prohibition of described lands forbids `player` to play this
    /// face of `card`, such as "lands from graveyards". Work: one evaluation
    /// for each rule.
    pub(super) fn described_land_prohibited(
        &self,
        player: PlayerId,
        card: ObjectId,
        face: Option<FaceDefId>,
    ) -> bool {
        let Ok(rules) = self.live_static_restrictions() else {
            return true;
        };
        let Some(face) = face.or_else(|| {
            self.card_definition(card)
                .and_then(|definition| self.pack.catalog().card(definition))
                .map(|card| card.default_face)
        }) else {
            return false;
        };
        let query = self.rules_query();
        let mana_value = self.pack.catalog().face_mana_value(face, 0);
        rules.iter().any(|live| {
            let StaticRestriction::Prohibition {
                act: ProhibitedAct::PlayLand(players),
                predicate: Some(predicate),
                words,
            } = &live.restriction
            else {
                return false;
            };
            binds(query, live, *players, player)
                && AsCast::face(&self.pack, face, mana_value).is_none_or(|land| {
                    land.reading(&self.state)
                        .cast_from(query, Some(card), player)
                        .satisfies_live(query, live, predicate, words)
                        .unwrap_or(true)
                })
        })
    }
}

/// The players whom a live rule forbids to cast now. A rule about the time of
/// a cast forbids only outside that time, also while a spell or ability
/// resolves (rules 101.2 and 608.2g).
fn cast_forbidden(
    engine: &MagicEngine,
    restriction: &StaticRestriction,
    caster: PlayerId,
) -> Option<ProhibitedPlayers> {
    let StaticRestriction::Prohibition { act, .. } = restriction else {
        return None;
    };
    match *act {
        // The history of the turn is read for these, by the caller.
        ProhibitedAct::CastSpell(players) | ProhibitedAct::CastAnotherSpell(players) => {
            Some(players)
        }
        ProhibitedAct::CastSpellOutsideSorceryTiming(players) => {
            (!engine.sorcery_timing(caster)).then_some(players)
        }
        ProhibitedAct::CastSpellOutsideOwnTurn(players) => {
            (engine.active_player() != Some(caster)).then_some(players)
        }
        ProhibitedAct::BlockAffected
        | ProhibitedAct::Block
        | ProhibitedAct::ByPlayer(_)
        | ProhibitedAct::BeTargeted(_)
        | ProhibitedAct::RequireBlockBy { .. }
        | ProhibitedAct::BlockByAffected
        | ProhibitedAct::DragsAttackers
        | ProhibitedAct::AttackNeedsCompanion
        | ProhibitedAct::BlockNeedsCompanion
        | ProhibitedAct::UntapStep
        | ProhibitedAct::EntersUntapped
        | ProhibitedAct::EntersUntappedUnderOpponent
        | ProhibitedAct::EntersUntappedUnderController
        | ProhibitedAct::EntersTapped
        | ProhibitedAct::EntersTappedUnderOpponent
        | ProhibitedAct::EntersTappedUnderController
        | ProhibitedAct::EntersUncastExiled
        | ProhibitedAct::CountsAsNamed
        | ProhibitedAct::CounterSpell(_)
        | ProhibitedAct::GainLife(_)
        | ProhibitedAct::LoseLife(_)
        | ProhibitedAct::ChangeLife(_)
        | ProhibitedAct::PayLifeForSpell(_)
        | ProhibitedAct::PayLifeForAbility(_)
        | ProhibitedAct::PayLifeForNonManaAbility(_)
        | ProhibitedAct::SacrificeForSpell(_)
        | ProhibitedAct::SacrificeForAbility(_)
        | ProhibitedAct::LoseGame(_)
        | ProhibitedAct::WinGame(_)
        | ProhibitedAct::Activate(..)
        | ProhibitedAct::PlayLand(_)
        | ProhibitedAct::LiftActivationLimit(..)
        | ProhibitedAct::Crew
        | ProhibitedAct::Live(..)
        | ProhibitedAct::Tax(..)
        | ProhibitedAct::LegendRule
        | ProhibitedAct::DamageRemoval
        | ProhibitedAct::IgnoredHexproof
        | ProhibitedAct::EvasionOfRecipient(_)
        | ProhibitedAct::EvasionAgainstRecipient(_)
        | ProhibitedAct::UntapInOtherSteps
        | ProhibitedAct::Change(_)
        | ProhibitedAct::PaysWithToughness(_)
        | ProhibitedAct::SpendAsAny(..)
        | ProhibitedAct::RequireTwoBlockers
        | ProhibitedAct::AttackedAtMost(_)
        | ProhibitedAct::DeclaredAtMost(_)
        | ProhibitedAct::ReplaceCount
        | ProhibitedAct::MayExert
        | ProhibitedAct::DemandsAttack { .. }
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
        | ProhibitedAct::HaveKeyword(_)
        | ProhibitedAct::AttachOnlyTo
        | ProhibitedAct::EnterBattlefieldFrom(_) => None,
    }
}

/// Whether a team takes this act together: it wins, loses, gains and loses
/// life and counts poison as one (rules 810.8a, 810.9g, 810.9h and 810.10c).
/// Each player draws, sacrifices, discards and gets other counters alone.
const fn shared_by_a_team(act: PlayerAct) -> bool {
    match act {
        PlayerAct::GainLife
        | PlayerAct::LoseLife
        | PlayerAct::LoseGame
        | PlayerAct::WinGame
        | PlayerAct::GetPoisonCounters => true,
        PlayerAct::GetCounters
        | PlayerAct::Draw
        | PlayerAct::MadeToSacrifice
        | PlayerAct::MadeToDiscard
        | PlayerAct::PayLife(_)
        | PlayerAct::SearchLibraries => false,
    }
}

/// Whether a live rule forbids `player` this act. A rule that binds a player
/// also binds that player's team for an act that the team takes together.
pub(super) fn player_prohibited(
    query: RulesQuery<'_>,
    player: PlayerId,
    act: PlayerAct,
) -> Result<bool, EngineFault> {
    let live = query.live_static_restrictions()?;
    if live.is_empty() {
        return Ok(false);
    }
    let team = query
        .active_game()
        .teams
        .values()
        .find(|team| shared_by_a_team(act) && team.members.contains(&player));
    Ok(live.iter().any(|live| {
        forbidden(&live.restriction, act).is_some_and(|players| {
            team.map_or_else(
                || binds(query, live, players, player),
                |team| {
                    team.members
                        .iter()
                        .any(|member| binds(query, live, players, *member))
                },
            )
        })
    }))
}

/// Whether a live rule keeps `object` tapped in its controller's untap step
/// (rule 502.3). A predicate that cannot be read keeps it tapped. Work: one
/// test for each rule of this act.
pub(super) fn keeps_tapped(
    query: RulesQuery<'_>,
    restrictions: &[LiveStaticRestriction],
    object: ObjectId,
) -> bool {
    restrictions.iter().any(|live| {
        let StaticRestriction::Prohibition {
            act: ProhibitedAct::UntapStep,
            predicate,
            words,
        } = &live.restriction
        else {
            return false;
        };
        let Some(predicate) = predicate else {
            return true;
        };
        // An entry choice of the source follows the words (rule 607.2d).
        let source = ObjectReference::Live(live.source);
        let mut inputs = words
            .iter()
            .map(|word| PredicateInput::SubtypeName(word))
            .collect::<Vec<_>>();
        inputs.push(PredicateInput::Object(&source));
        let Ok(values) = query.current_characteristics_shared(live.source) else {
            return true;
        };
        predicate_holds(
            &query,
            &ObjectReference::Live(object),
            predicate,
            &inputs,
            &values.text_substitutions,
        )
        .unwrap_or(true)
    })
}

/// Whether a live rule forbids countering `spell`, which `controller`
/// controls (rule 701.6a). A predicate that cannot be read forbids. Work:
/// one test for each rule of this act.
pub(super) fn counter_forbidden(
    query: RulesQuery<'_>,
    spell: ObjectId,
    controller: PlayerId,
) -> Result<bool, EngineFault> {
    for live in query.live_static_restrictions()?.iter() {
        let StaticRestriction::Prohibition {
            act: ProhibitedAct::CounterSpell(players),
            predicate,
            words,
        } = &live.restriction
        else {
            continue;
        };
        if !binds(query, live, *players, controller) {
            continue;
        }
        let Some(predicate) = predicate else {
            return Ok(true);
        };
        let source = ObjectReference::Live(live.source);
        let mut inputs = words
            .iter()
            .map(|word| PredicateInput::SubtypeName(word))
            .collect::<Vec<_>>();
        inputs.push(PredicateInput::Object(&source));
        let values = query
            .current_characteristics_shared(live.source)
            .map_err(|_| EngineFault::Characteristics)?;
        if predicate_holds(
            &query,
            &ObjectReference::Live(spell),
            predicate,
            &inputs,
            &values.text_substitutions,
        )
        .unwrap_or(true)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether one of these spell prohibitions covers the spell. `unknown` is the
/// answer when a filter reads a value that is not chosen yet.
fn covers(
    engine: &MagicEngine,
    rules: &[LiveStaticRestriction],
    spell: &AsCast<'_>,
    unknown: bool,
) -> bool {
    rules.iter().any(|live| {
        let StaticRestriction::Prohibition {
            predicate, words, ..
        } = &live.restriction
        else {
            return false;
        };
        predicate.as_ref().is_none_or(|predicate| {
            spell
                .satisfies_live(engine.rules_query(), live, predicate, words)
                .unwrap_or(unknown)
        })
    })
}

/// Whether a limit of one spell a turn does not forbid yet: `caster` has
/// cast no spell that it describes. It reads the spells of this turn once.
fn awaits_first_spell(
    query: RulesQuery<'_>,
    live: &LiveStaticRestriction,
    caster: PlayerId,
) -> bool {
    matches!(
        &live.restriction,
        StaticRestriction::Prohibition {
            act: ProhibitedAct::CastAnotherSpell(_),
            predicate,
            words,
        } if super::standing_spells::first_this_turn(
            query,
            live,
            caster,
            (predicate.as_ref(), None),
            words,
            None,
        )
    )
}

impl MagicEngine {
    /// The live prohibitions on spells that bind `caster`.
    fn spell_prohibitions(
        &self,
        caster: PlayerId,
    ) -> Result<Vec<LiveStaticRestriction>, EngineFault> {
        let live = self.live_static_restrictions()?;
        if live.is_empty() {
            return Ok(Vec::new());
        }
        let query = self.rules_query();
        Ok(live
            .iter()
            .filter(|live| {
                cast_forbidden(self, &live.restriction, caster)
                    .is_some_and(|players| binds(query, live, players, caster))
                    && !awaits_first_spell(query, live, caster)
            })
            .cloned()
            .collect())
    }

    /// Whether `caster` may begin to cast some face of this card. A choice
    /// that is made during casting can lift a prohibition (rule 601.3a), so
    /// an unchosen X does not forbid.
    pub(in crate::game) fn described_card_allowed(
        &self,
        caster: PlayerId,
        definition: CardDefId,
        card_object: Option<ObjectId>,
    ) -> Result<bool, EngineFault> {
        let rules = self.spell_prohibitions(caster)?;
        if rules.is_empty() {
            return Ok(true);
        }
        let catalog = self.pack.catalog();
        let card = catalog
            .card(definition)
            .ok_or(EngineFault::Characteristics)?;
        let mut spells = false;
        for face_id in &card.faces {
            if self.pack.is_land_face(*face_id) {
                continue;
            }
            spells = true;
            let face = catalog.face(*face_id).ok_or(EngineFault::Characteristics)?;
            let variable = catalog
                .cost(face.mana_cost)
                .ok_or(EngineFault::Characteristics)?
                .symbols
                .contains(&ManaSymbol::Variable);
            let mana_value = if variable {
                None
            } else {
                catalog.face_mana_value(*face_id, 0)
            };
            let spell = AsCast::face(&self.pack, *face_id, mana_value)
                .ok_or(EngineFault::Characteristics)?
                .reading(&self.state)
                .cast_from(self.rules_query(), card_object, caster);
            if !covers(self, &rules, &spell, false) {
                return Ok(true);
            }
        }
        Ok(!spells)
    }

    /// Whether `caster` may cast this face with this chosen X.
    pub(in crate::game) fn described_face_allowed(
        &self,
        caster: PlayerId,
        face: FaceDefId,
        x: i64,
        card: ObjectId,
    ) -> Result<bool, EngineFault> {
        let rules = self.spell_prohibitions(caster)?;
        if rules.is_empty() {
            return Ok(true);
        }
        let mana_value = self.pack.catalog().face_mana_value(face, x);
        let spell = AsCast::face(&self.pack, face, mana_value)
            .ok_or(EngineFault::Characteristics)?
            .reading(&self.state)
            .cast_from(self.rules_query(), Some(card), caster);
        Ok(!covers(self, &rules, &spell, true))
    }

    /// Whether `caster` may cast a face-down spell (rule 708.4).
    pub(in crate::game) fn described_face_down_allowed(
        &self,
        caster: PlayerId,
        card: Option<ObjectId>,
    ) -> Result<bool, EngineFault> {
        let rules = self.spell_prohibitions(caster)?;
        let face_down = AsCast::face_down(&self.pack)
            .reading(&self.state)
            .cast_from(self.rules_query(), card, caster);
        // Without its card a rule about a zone does not answer yet; the check
        // of the zone change decides then.
        Ok(rules.is_empty() || !covers(self, &rules, &face_down, card.is_some()))
    }

    /// Whether `caster` may cast a copy of a card with these values.
    pub(in crate::game) fn described_copy_allowed(
        &self,
        caster: PlayerId,
        values: &CopiableValues,
        mana_value: i64,
        card: ObjectId,
    ) -> Result<bool, EngineFault> {
        let rules = self.spell_prohibitions(caster)?;
        Ok(rules.is_empty()
            || !covers(
                self,
                &rules,
                &AsCast::values(&self.pack, values, Some(mana_value))
                    .reading(&self.state)
                    .cast_from(self.rules_query(), Some(card), caster),
                true,
            ))
    }
}

/// Whether `object` untaps in the untap steps of players other than its
/// controller (rule 502.3): by a rule of its own ability or by a
/// contribution that selects it. A read that fails leaves it tapped. Work:
/// one pass over the live rules and one read of the object.
pub(super) fn untaps_in_other_steps(
    query: RulesQuery<'_>,
    restrictions: &[LiveStaticRestriction],
    object: ObjectId,
) -> Result<bool, EngineFault> {
    let shares = |restriction: &StaticRestriction| {
        matches!(
            restriction,
            StaticRestriction::Prohibition {
                act: ProhibitedAct::UntapInOtherSteps,
                ..
            }
        )
    };
    if restrictions
        .iter()
        .any(|live| live.source == object && shares(&live.restriction))
    {
        return Ok(true);
    }
    Ok(query.contributed_restrictions(object)?.iter().any(shares))
}

#[cfg(test)]
mod team_tests {
    use super::{PlayerAct, shared_by_a_team};

    #[test]
    fn a_rule_about_one_player_leaves_the_teammate_free() {
        for act in [
            PlayerAct::Draw,
            PlayerAct::GetCounters,
            PlayerAct::MadeToSacrifice,
            PlayerAct::MadeToDiscard,
        ] {
            assert!(!shared_by_a_team(act), "{act:?}");
        }
        for act in [
            PlayerAct::GainLife,
            PlayerAct::LoseLife,
            PlayerAct::LoseGame,
            PlayerAct::WinGame,
            PlayerAct::GetPoisonCounters,
        ] {
            assert!(shared_by_a_team(act), "{act:?}");
        }
    }
}
