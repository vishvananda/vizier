//! Block legality for a whole board. `can_block_attacker` reads, for one
//! pair, what an attacker cannot be blocked by and what a blocker cannot
//! block: its keywords, its static restrictions, whether it is a wall or
//! blockable only by walls, the land types its defender controls. Each of
//! those is a fact of one object or one player, so an oracle remembers
//! them across the pairs of a board and a preview, a forced block or an
//! evaluation asks about every pair for the cost of deriving each object
//! once. The answer for a pair is the one `can_block_attacker` gives.

use std::cell::RefCell;
use std::collections::BTreeMap;

use vizier_content_magic::{BasicLandType, LandType, PermanentType, StaticRestriction};
use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::{BlockEvasion, ProhibitedAct};

use super::MagicEngine;
use crate::state::{CurrentCharacteristics, derive_characteristics_shared};

type BlockerQualification = (Vec<PermanentType>, vizier_content_magic::ManaColor);

pub(in crate::game) struct BlockOracle<'a> {
    engine: &'a MagicEngine,
    observer_free: bool,
    unblockable: RefCell<BTreeMap<ObjectId, bool>>,
    keywords: RefCell<BTreeMap<(ObjectId, &'static str), bool>>,
    characteristics: RefCell<BTreeMap<ObjectId, Option<std::sync::Arc<CurrentCharacteristics>>>>,
    restrictions: RefCell<BTreeMap<ObjectId, Option<Vec<StaticRestriction>>>>,
    walls_only: RefCell<BTreeMap<ObjectId, Option<bool>>>,
    type_restrictions: RefCell<BTreeMap<ObjectId, Option<Vec<Vec<PermanentType>>>>>,
    blocker_qualifications: RefCell<BTreeMap<ObjectId, Option<Vec<BlockerQualification>>>>,
    color_restrictions: RefCell<BTreeMap<ObjectId, Option<Vec<vizier_content_magic::ManaColor>>>>,
    lands: RefCell<BTreeMap<(PlayerId, String), bool>>,
    snow_lands: RefCell<BTreeMap<(PlayerId, String), bool>>,
    any_snow_lands: RefCell<BTreeMap<PlayerId, bool>>,
    defending_players: RefCell<BTreeMap<ObjectId, Option<PlayerId>>>,
    /// What each permanent has protection from; a fault reads as nothing.
    protection: RefCell<BTreeMap<ObjectId, Option<Vec<crate::state::ProtectionGrant>>>>,
    /// Each object's colors as a source of blocking; a fault reads as none.
    colors: RefCell<BTreeMap<ObjectId, Option<vizier_content_magic::ColorSet>>>,
    artifacts: RefCell<BTreeMap<ObjectId, Option<bool>>>,
    /// Whether any permanent ignores landwalk; a fault reads as not ignored.
    landwalk_ignored: RefCell<Option<bool>>,
}

impl<'a> BlockOracle<'a> {
    pub(in crate::game) fn new(engine: &'a MagicEngine) -> Self {
        Self {
            observer_free: engine.rules_query().has_vanilla_combat_battlefield(),
            engine,
            unblockable: RefCell::default(),
            keywords: RefCell::default(),
            characteristics: RefCell::default(),
            restrictions: RefCell::default(),
            walls_only: RefCell::default(),
            type_restrictions: RefCell::default(),
            blocker_qualifications: RefCell::default(),
            color_restrictions: RefCell::default(),
            lands: RefCell::default(),
            snow_lands: RefCell::default(),
            any_snow_lands: RefCell::default(),
            defending_players: RefCell::default(),
            protection: RefCell::default(),
            colors: RefCell::default(),
            artifacts: RefCell::default(),
            landwalk_ignored: RefCell::default(),
        }
    }

    /// Whether `attacker` has protection from `blocker`, as
    /// `MagicEngine::protection_allows_block` answers, with each object's
    /// grants and colors read once.
    fn protection_allows_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        let Some(colors) = *self.colors.borrow_mut().entry(blocker).or_insert_with(|| {
            super::protection::reference_colors(
                &self.engine.state,
                &self.engine.pack,
                &self.engine.characteristic_rules,
                &crate::state::ObjectReference::Live(blocker),
            )
            .ok()
        }) else {
            return false;
        };
        let Some(artifact) = *self
            .artifacts
            .borrow_mut()
            .entry(blocker)
            .or_insert_with(|| {
                super::protection::reference_is_artifact(
                    &self.engine.state,
                    &self.engine.pack,
                    &self.engine.characteristic_rules,
                    &crate::state::ObjectReference::Live(blocker),
                )
                .ok()
            })
        else {
            return false;
        };
        let mut protection = self.protection.borrow_mut();
        let grants = protection.entry(attacker).or_insert_with(|| {
            let permanent = self
                .engine
                .state
                .objects()
                .get(attacker)
                .is_some_and(|object| {
                    matches!(object.role, crate::state::ObjectRole::Permanent(_))
                });
            if !permanent {
                return Some(Vec::new());
            }
            crate::state::protection_grants(
                &self.engine.state,
                self.engine.pack.catalog(),
                &self.engine.characteristic_rules,
                attacker,
            )
            .ok()
        });
        grants.as_deref().is_some_and(|grants| {
            super::protection::protection_matches(
                grants,
                colors,
                artifact,
                None,
                &|quality, grant_source| {
                    super::protection::object_quality_holds(
                        super::query::RulesQuery::new(
                            &self.engine.state,
                            &self.engine.pack,
                            &self.engine.characteristic_rules,
                        ),
                        &crate::state::ObjectReference::Live(blocker),
                        quality,
                        grant_source,
                        colors,
                    )
                },
            )
            .is_ok_and(|protected| !protected)
        })
    }

    /// Whether `blocker` may block `attacker` under every restriction the
    /// engine knows, as `MagicEngine::can_block_attacker` answers.
    pub(in crate::game) fn can_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        if self.observer_free
            && self
                .engine
                .state
                .objects()
                .get(blocker)
                .is_some_and(|object| matches!(object.role, crate::state::ObjectRole::Permanent(_)))
            && self
                .engine
                .state
                .objects()
                .get(attacker)
                .is_some_and(|object| matches!(object.role, crate::state::ObjectRole::Permanent(_)))
        {
            if crate::state::verifying_memos() {
                assert!(
                    self.can_block_full(blocker, attacker),
                    "observer-free battlefield disagreed with BlockOracle::can_block"
                );
            }
            return true;
        }
        self.can_block_full(blocker, attacker)
    }

    fn can_block_full(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        !self.unblockable(attacker)
            && self.shadow_allows_block(blocker, attacker)
            && (self.flying_allows_block(blocker, attacker)
                || self.sets_aside(blocker, attacker, BlockEvasion::Flying))
            && (!self.has_keyword(attacker, "Horsemanship")
                || self.has_keyword(blocker, "Horsemanship"))
            && self.fear_allows_block(blocker, attacker)
            && self.intimidate_allows_block(blocker, attacker)
            && self.skulk_allows_block(blocker, attacker)
            && self.wall_restrictions_allow_block(blocker, attacker)
            && self.landwalk_allows_block(blocker, attacker)
            && self.protection_allows_block(blocker, attacker)
            && !super::rule_query_effect::cant_block_source(self.engine, blocker, attacker)
            && self.static_restrictions_allow_block(blocker, attacker)
            && !super::unblockable::described_blockers_prohibit(self.engine, blocker, attacker)
            && !super::live_rules::prohibits_pair(self.engine, blocker, attacker)
            && super::combat_partition::allows_block(self.engine, blocker, attacker)
    }

    fn unblockable(&self, attacker: ObjectId) -> bool {
        *self
            .unblockable
            .borrow_mut()
            .entry(attacker)
            .or_insert_with(|| super::unblockable::cant_be_blocked(self.engine, attacker))
    }

    fn has_keyword(&self, object: ObjectId, keyword: &'static str) -> bool {
        *self
            .keywords
            .borrow_mut()
            .entry((object, keyword))
            .or_insert_with(|| self.engine.object_has_keyword(object, keyword))
    }

    fn characteristics(&self, object: ObjectId) -> Option<std::sync::Arc<CurrentCharacteristics>> {
        self.characteristics
            .borrow_mut()
            .entry(object)
            .or_insert_with(|| {
                derive_characteristics_shared(
                    &self.engine.state,
                    self.engine.pack.catalog(),
                    &self.engine.characteristic_rules,
                    object,
                )
                .ok()
            })
            .clone()
    }

    fn power(&self, object: ObjectId) -> Option<CheckedI64> {
        self.characteristics(object)?.power
    }

    fn restrictions(&self, object: ObjectId) -> Option<Vec<StaticRestriction>> {
        self.restrictions
            .borrow_mut()
            .entry(object)
            .or_insert_with(|| self.engine.static_restrictions(object))
            .clone()
    }

    fn walls_only(&self, attacker: ObjectId) -> Option<bool> {
        *self
            .walls_only
            .borrow_mut()
            .entry(attacker)
            .or_insert_with(|| {
                crate::state::blockable_only_by_walls(
                    &self.engine.state,
                    self.engine.pack.catalog(),
                    &self.engine.characteristic_rules,
                    attacker,
                )
                .ok()
            })
    }

    fn type_restrictions(&self, attacker: ObjectId) -> Option<Vec<Vec<PermanentType>>> {
        self.type_restrictions
            .borrow_mut()
            .entry(attacker)
            .or_insert_with(|| {
                crate::state::cant_be_blocked_by_permanent_types(
                    &self.engine.state,
                    self.engine.pack.catalog(),
                    &self.engine.characteristic_rules,
                    attacker,
                )
                .ok()
            })
            .clone()
    }

    fn color_restrictions(
        &self,
        attacker: ObjectId,
    ) -> Option<Vec<vizier_content_magic::ManaColor>> {
        self.color_restrictions
            .borrow_mut()
            .entry(attacker)
            .or_insert_with(|| {
                crate::state::cant_be_blocked_by_colors(
                    &self.engine.state,
                    self.engine.pack.catalog(),
                    &self.engine.characteristic_rules,
                    attacker,
                )
                .ok()
            })
            .clone()
    }

    fn blocker_qualifications(&self, attacker: ObjectId) -> Option<Vec<BlockerQualification>> {
        self.blocker_qualifications
            .borrow_mut()
            .entry(attacker)
            .or_insert_with(|| {
                crate::state::blockable_only_by_permanent_types_or_color(
                    &self.engine.state,
                    self.engine.pack.catalog(),
                    &self.engine.characteristic_rules,
                    attacker,
                )
                .ok()
            })
            .clone()
    }

    fn controls_land_subtype(&self, player: PlayerId, subtype: &str) -> bool {
        if let Some(known) = self.lands.borrow().get(&(player, subtype.to_owned())) {
            return *known;
        }
        let known = self.engine.controls_land_subtype(player, subtype);
        self.lands
            .borrow_mut()
            .insert((player, subtype.to_owned()), known);
        known
    }

    fn controls_snow_land_subtype(&self, player: PlayerId, subtype: &str) -> bool {
        if let Some(known) = self.snow_lands.borrow().get(&(player, subtype.to_owned())) {
            return *known;
        }
        let known = self.engine.controls_snow_land_subtype(player, subtype);
        self.snow_lands
            .borrow_mut()
            .insert((player, subtype.to_owned()), known);
        known
    }

    fn defending_player(&self, attacker: ObjectId) -> Option<PlayerId> {
        *self
            .defending_players
            .borrow_mut()
            .entry(attacker)
            .or_insert_with(|| {
                crate::state::defending_player_for_attacker(&self.engine.state, attacker)
            })
    }

    fn controls_snow_land(&self, player: PlayerId) -> bool {
        if let Some(known) = self.any_snow_lands.borrow().get(&player) {
            return *known;
        }
        let known = crate::state::controlled_snow_land_count(
            &self.engine.state,
            self.engine.pack.catalog(),
            &self.engine.characteristic_rules,
            self.engine.rules_query().address().game,
            player,
        )
        .is_ok_and(|count| count > 0);
        self.any_snow_lands.borrow_mut().insert(player, known);
        known
    }

    fn flying_allows_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        super::blocking_predicates::flying_allows_block(
            self.has_keyword(attacker, "Flying"),
            || self.has_keyword(blocker, "Flying"),
            || self.has_keyword(blocker, "Reach"),
        )
    }

    fn shadow_allows_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        let shadow = self.has_keyword(attacker, "Shadow");
        shadow == self.has_keyword(blocker, "Shadow")
            || shadow && self.sets_aside(blocker, attacker, BlockEvasion::Shadow)
    }

    /// Whether a permission lets this pair ignore one evasion ability of the
    /// attacker: a rule of the attacker or of the blocker (rule 609.4).
    fn sets_aside(&self, blocker: ObjectId, attacker: ObjectId, evasion: BlockEvasion) -> bool {
        let holds = |object, act| {
            self.restrictions(object).is_some_and(|restrictions| {
                restrictions.contains(&StaticRestriction::Prohibition {
                    act,
                    predicate: None,
                    words: Vec::new(),
                })
            })
        };
        holds(attacker, ProhibitedAct::EvasionOfRecipient(evasion))
            || holds(blocker, ProhibitedAct::EvasionAgainstRecipient(evasion))
    }

    fn fear_allows_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        if !self.has_keyword(attacker, "Fear") {
            return true;
        }
        let Some(characteristics) = self.characteristics(blocker) else {
            return false;
        };
        let artifact = self
            .engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Artifact");
        characteristics
            .colors
            .contains(vizier_content_magic::ManaColor::Black)
            || artifact
                .is_some_and(|artifact| characteristics.type_line.card_types.contains(&artifact))
    }

    fn intimidate_allows_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        if !self.has_keyword(attacker, "Intimidate") {
            return true;
        }
        let (Some(attacker), Some(blocker)) = (
            self.characteristics(attacker),
            self.characteristics(blocker),
        ) else {
            return false;
        };
        let artifact = self
            .engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Artifact");
        super::intimidate::allows_block(
            attacker.colors,
            blocker.colors,
            artifact.is_some_and(|artifact| blocker.type_line.card_types.contains(&artifact)),
        )
    }

    fn skulk_allows_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        !self.has_keyword(attacker, "Skulk")
            || self
                .power(attacker)
                .zip(self.power(blocker))
                .is_some_and(|(attacker, blocker)| {
                    super::skulk::allows_block(attacker.get(), blocker.get())
                })
    }

    fn wall_restrictions_allow_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        let Some(restricted) = self.walls_only(attacker) else {
            return false;
        };
        let Some(wall) = self
            .engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for("Wall")
        else {
            return !restricted;
        };
        let Some(blocker_characteristics) = self.characteristics(blocker) else {
            return false;
        };
        let blocker_is_wall = blocker_characteristics.type_line.subtypes.contains(&wall);
        let Some(attacker_restrictions) = self.restrictions(attacker) else {
            return false;
        };
        let blocker_is_flying = attacker_restrictions
            .contains(&StaticRestriction::BlockableOnlyByWallsOrFlying)
            && self.has_keyword(blocker, "Flying");
        let attacker_rejects_walls = attacker_restrictions
            .contains(&StaticRestriction::CantBeBlockedByWalls)
            || super::unblockable::cant_be_blocked_by_walls(self.engine.rules_query(), attacker);
        (!restricted || blocker_is_wall)
            && (!attacker_restrictions.contains(&StaticRestriction::BlockableOnlyByWallsOrFlying)
                || blocker_is_wall
                || blocker_is_flying)
            && !(blocker_is_wall && attacker_rejects_walls)
    }

    /// Whether any permanent on the battlefield turns landwalk off for every
    /// creature. This is a fact of the board rather than of one pair, so the
    /// oracle derives it once.
    fn landwalk_is_ignored(&self) -> bool {
        if let Some(known) = *self.landwalk_ignored.borrow() {
            return known;
        }
        let known = self
            .engine
            .objects_in(
                self.engine
                    .location(crate::state::ZoneKind::Battlefield, None),
            )
            .iter()
            .copied()
            .any(|source| {
                self.restrictions(source).is_some_and(|restrictions| {
                    restrictions.contains(&StaticRestriction::LandwalkDoesNotApply)
                })
            });
        *self.landwalk_ignored.borrow_mut() = Some(known);
        known
    }

    fn landwalk_allows_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        if self.landwalk_is_ignored() || self.sets_aside(blocker, attacker, BlockEvasion::Landwalk)
        {
            return true;
        }
        let Some(defending_player) = self.engine.controller(blocker) else {
            return false;
        };
        BasicLandType::ALL
            .into_iter()
            .filter(|land_type| self.has_keyword(attacker, land_type.landwalk_name()))
            .filter(|land_type| !self.sets_aside(blocker, attacker, walk_of(*land_type)))
            .all(|land_type| !self.controls_land_subtype(defending_player, land_type.oracle_name()))
            && vizier_content_magic::LandwalkLandQuality::ALL
                .into_iter()
                .filter(|quality| self.has_keyword(attacker, quality.oracle_name()))
                .all(|quality| !self.engine.controls_land_quality(defending_player, quality))
            && self.restrictions(attacker).is_some_and(|restrictions| {
                restrictions
                    .into_iter()
                    .all(|restriction| match restriction {
                        StaticRestriction::LandwalkSubtype { subtype } => {
                            !self.controls_land_subtype(defending_player, &subtype)
                        }
                        StaticRestriction::LandwalkLandQuality(quality) => {
                            !self.engine.controls_land_quality(defending_player, quality)
                        }
                        StaticRestriction::SnowLandwalkSubtype { subtype } => {
                            !self.controls_snow_land_subtype(defending_player, &subtype)
                        }
                        _ => true,
                    })
            })
            && self
                .characteristics(attacker)
                .is_some_and(|characteristics| {
                    characteristics.landwalk_land_types.iter().all(|land_type| {
                        walk_of_land(*land_type)
                            .is_some_and(|walk| self.sets_aside(blocker, attacker, walk))
                            || !self
                                .controls_land_subtype(defending_player, land_type.oracle_name())
                    }) && characteristics
                        .landwalk_snow_land_types
                        .iter()
                        .all(|land_type| {
                            !self.controls_snow_land_subtype(
                                defending_player,
                                land_type.oracle_name(),
                            )
                        })
                })
    }

    fn static_restrictions_allow_block(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        let Some(restrictions) = self.restrictions(blocker) else {
            return false;
        };
        let Some(attacker_power) = self.power(attacker) else {
            return false;
        };
        let Some(attacker_characteristics) = self.characteristics(attacker) else {
            return false;
        };
        let Some(blocker_characteristics) = self.characteristics(blocker) else {
            return false;
        };
        let blocker_allowed = restrictions
            .into_iter()
            .all(|restriction| match restriction {
                StaticRestriction::CantBlock => false,
                StaticRestriction::CanBlockOnlyFlying => self.has_keyword(attacker, "Flying"),
                StaticRestriction::CantBlockAttackerPowerAtLeast { minimum_power } => {
                    attacker_power < CheckedI64::new(minimum_power)
                }
                StaticRestriction::CantBlockAttackerColorPowerAtLeast {
                    color,
                    minimum_power,
                } => {
                    attacker_power < CheckedI64::new(minimum_power)
                        || !attacker_characteristics.colors.contains(color)
                }
                StaticRestriction::DescribedBlock {
                    act: vizier_rules::ProhibitedAct::BlockByAffected,
                    predicate,
                    operands,
                } => super::unblockable::allows_other(
                    self.engine.rules_query(),
                    &predicate,
                    &operands,
                    attacker,
                ),
                StaticRestriction::ByPlayer {
                    rule,
                    predicate,
                    operands,
                    you,
                } => !super::combat_player_rule::forbids_block(
                    self.engine,
                    (rule, predicate.as_ref(), &operands),
                    you,
                    attacker,
                ),
                _ => true,
            });
        if !blocker_allowed {
            return false;
        }
        let Some(attacker_restrictions) = self.restrictions(attacker) else {
            return false;
        };
        let intrinsic_allows =
            attacker_restrictions
                .into_iter()
                .all(|restriction| match restriction {
                    StaticRestriction::CantBeBlocked => false,
                    StaticRestriction::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent => {
                        let Some(owner) = self.engine.object_owner(attacker) else {
                            return false;
                        };
                        let Some(defender) = self
                            .engine
                            .active_flow()
                            .combat
                            .as_ref()
                            .and_then(|combat| {
                                combat
                                    .attackers
                                    .iter()
                                    .find(|assignment| assignment.attacker == attacker)
                            })
                            .and_then(|assignment| assignment.current_defender.as_ref())
                        else {
                            return false;
                        };
                        super::owner_bound_evasion::defender_is_owner_or_controlled_permanent(
                            defender,
                            owner,
                            |permanent| match permanent {
                                crate::state::ObjectReference::Live(object) => self
                                    .engine
                                    .rules_query()
                                    .current_controller(*object)
                                    .ok()
                                    .flatten(),
                                crate::state::ObjectReference::LastKnown(_) => None,
                            },
                        )
                    }
                    StaticRestriction::CantBeBlockedByLowerPower => self
                        .power(attacker)
                        .zip(blocker_characteristics.power)
                        .is_some_and(|(attacker_power, blocker_power)| {
                            blocker_power >= attacker_power
                        }),
                    StaticRestriction::CantBeBlockedByGreaterPower => self
                        .power(attacker)
                        .zip(blocker_characteristics.power)
                        .is_some_and(|(attacker_power, blocker_power)| {
                            blocker_power <= attacker_power
                        }),
                    StaticRestriction::CantBeBlockedByPermanentTypes { permanent_types } => !self
                        .engine
                        .blocker_has_permanent_types(&blocker_characteristics, &permanent_types),
                    StaticRestriction::DescribedBlock {
                        act: vizier_rules::ProhibitedAct::BlockAffected,
                        predicate,
                        operands,
                    } => super::unblockable::allows_other(
                        self.engine.rules_query(),
                        &predicate,
                        &operands,
                        blocker,
                    ),
                    StaticRestriction::ByPlayer {
                        rule,
                        predicate,
                        operands,
                        you: _,
                    } => !super::combat_player_rule::forbids_being_blocked(
                        self.engine,
                        (rule, predicate.as_ref(), &operands),
                        blocker,
                    ),
                    StaticRestriction::CantBeBlockedByColors { colors } => !colors
                        .iter()
                        .any(|color| blocker_characteristics.colors.contains(*color)),
                    StaticRestriction::CantBeBlockedByKeyword { keyword } => self
                        .engine
                        .pack
                        .catalog()
                        .registries
                        .keywords
                        .id_for(keyword.oracle_name())
                        .is_some_and(|keyword| {
                            !blocker_characteristics.keywords.contains(&keyword)
                        }),
                    StaticRestriction::CantBeBlockedByBlockerPowerAtLeast { minimum_power } => {
                        blocker_characteristics
                            .power
                            .is_some_and(|power| power < CheckedI64::new(minimum_power))
                    }
                    StaticRestriction::CantBeBlockedByBlockerPowerAtMost { maximum_power } => {
                        blocker_characteristics
                            .power
                            .is_some_and(|power| power > CheckedI64::new(maximum_power))
                    }
                    StaticRestriction::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
                        minimum_power,
                    } => {
                        let controls_snow_land = self
                            .defending_player(attacker)
                            .is_some_and(|player| self.controls_snow_land(player));
                        !controls_snow_land
                            || self
                                .power(blocker)
                                .is_some_and(|power| power < CheckedI64::new(minimum_power))
                    }
                    _ => true,
                });
        if !intrinsic_allows {
            return false;
        }
        self.type_restrictions(attacker)
            .is_some_and(|restrictions| {
                restrictions.into_iter().all(|permanent_types| {
                    !self
                        .engine
                        .blocker_has_permanent_types(&blocker_characteristics, &permanent_types)
                })
            })
            && self.color_restrictions(attacker).is_some_and(|colors| {
                colors
                    .into_iter()
                    .all(|color| !blocker_characteristics.colors.contains(color))
            })
            && self
                .blocker_qualifications(attacker)
                .is_some_and(|restrictions| {
                    restrictions.into_iter().all(|(permanent_types, color)| {
                        self.engine
                            .blocker_has_permanent_types(&blocker_characteristics, &permanent_types)
                            || (blocker_characteristics.colors.contains(color)
                                && self.engine.blocker_has_permanent_types(
                                    &blocker_characteristics,
                                    &[PermanentType::Creature],
                                ))
                    })
                })
    }
}

impl MagicEngine {
    /// An oracle of block legality for this board, remembering each
    /// object's facts across the pairs it is asked about.
    pub(in crate::game) fn block_oracle(&self) -> BlockOracle<'_> {
        BlockOracle::new(self)
    }
}

/// The permission that sets aside the landwalk of this basic land type.
fn walk_of(land_type: BasicLandType) -> BlockEvasion {
    match land_type {
        BasicLandType::Plains => BlockEvasion::Plainswalk,
        BasicLandType::Island => BlockEvasion::Islandwalk,
        BasicLandType::Swamp => BlockEvasion::Swampwalk,
        BasicLandType::Mountain => BlockEvasion::Mountainwalk,
        BasicLandType::Forest => BlockEvasion::Forestwalk,
    }
}

/// The permission for the landwalk of this land type alone. Only the basic
/// types have one; "landwalk abilities" sets aside every type.
fn walk_of_land(land_type: LandType) -> Option<BlockEvasion> {
    match land_type {
        LandType::Plains => Some(BlockEvasion::Plainswalk),
        LandType::Island => Some(BlockEvasion::Islandwalk),
        LandType::Swamp => Some(BlockEvasion::Swampwalk),
        LandType::Mountain => Some(BlockEvasion::Mountainwalk),
        LandType::Forest => Some(BlockEvasion::Forestwalk),
        LandType::Cave
        | LandType::Desert
        | LandType::Gate
        | LandType::Lair
        | LandType::Locus
        | LandType::Mine
        | LandType::Planet
        | LandType::PowerPlant
        | LandType::Sphere
        | LandType::Tower
        | LandType::Town
        | LandType::Urzas => None,
    }
}
