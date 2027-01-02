#![forbid(clippy::wildcard_enum_match_arm)]
use super::text_provenance::rules_text_provenance;
use super::{
    MagicEngine, MatchStatus, ObjectId, ObjectRole, PlayerId, RegionOrder, RegionScope,
    ViewerProjection, VisibilityPolicy, VisibleAttacker, VisibleBlocker, VisibleCombat,
    VisibleCounter, VisiblePermanentDetail, VisibleTerminal, VisibleZone, WinLossDraw, ZoneKind,
    checked_len,
};
use crate::VisibleRulesTextBlock;
use crate::state::{Color, TextWordSubstitution};
use vizier_content_magic::{ReminderPolicy, RulesTextRenderer, RulesTextSubstitution};

impl MagicEngine {
    pub(super) fn project_activation_label(
        &self,
        source: ObjectId,
        current: &crate::state::CurrentCharacteristics,
        ability: vizier_content_magic::AbilityDefId,
        ordinal: u32,
    ) -> String {
        if let Some(state) = self.rules_query().object(source) {
            let (blocks, complete) =
                self.project_characteristic_rules_text(state, current, Some(ability));
            if complete && !blocks.is_empty() {
                return blocks
                    .iter()
                    .map(|block| {
                        block
                            .tokens
                            .iter()
                            .map(|token| token.text.as_str())
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
            }
        }
        format!("Activate ability {}", ordinal + 1)
    }

    /// How many of these objects are cards. A token that returned to a hand
    /// is none; it waits there until state-based actions remove it (rules
    /// 111.7 and 704.5d).
    pub(in crate::game) fn cards_among<'a>(
        &self,
        objects: impl IntoIterator<Item = &'a ObjectId>,
    ) -> u32 {
        let query = self.rules_query();
        checked_len(
            objects
                .into_iter()
                .filter(|id| query.object(**id).is_some_and(|object| !object.is_token()))
                .count(),
        )
    }

    pub(super) fn project_zones(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Vec<VisibleZone> {
        self.active_game()
            .regions
            .iter()
            .map(|(_, region)| {
                let owner = match region.scope {
                    RegionScope::Player(player) => Some(player),
                    RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(_) => None,
                };
                let visible = self.visible_region_objects_cow(region.id, viewer);
                VisibleZone {
                    kind: region.kind,
                    owner,
                    count: if region.kind == ZoneKind::Hand {
                        self.cards_among(&region.loose_objects)
                    } else {
                        checked_len(region.loose_objects.len())
                    },
                    cards: self.project_cards(viewer, &visible, projection),
                }
            })
            .collect()
    }

    pub(in crate::game) fn visible_region_objects(
        &self,
        region: crate::state::RegionId,
        viewer: PlayerId,
    ) -> Vec<ObjectId> {
        self.visible_region_objects_cow(region, viewer).into_owned()
    }

    fn in_flight_visible_library_objects(
        &self,
        query: crate::game::query::RulesQuery<'_>,
        region: &crate::state::RegionState,
        viewer: PlayerId,
        owner: Option<PlayerId>,
    ) -> Option<Vec<ObjectId>> {
        let in_flight = self.in_flight.as_ref()?;
        // A choice of objects to pay a cost precedes any inspection in
        // the effect. Apply this check once, before reading the library.
        if matches!(
            in_flight.stage,
            crate::game::in_flight::InFlightStage::Payment(_)
                | crate::game::in_flight::InFlightStage::Targets { .. }
                | crate::game::in_flight::InFlightStage::Variables { .. }
                | crate::game::in_flight::InFlightStage::Modes { .. }
                | crate::game::in_flight::InFlightStage::ObjectGroupChoice {
                    kind: crate::ObjectGroupChoiceKind::CostPayment,
                    ..
                }
        ) || in_flight.address != query.address()
            || self.decision_authority(in_flight.decision_player) != Some(viewer)
        {
            return None;
        }
        let subject = in_flight.subject.object_opt()?;
        if let Some(objects) =
            crate::game::library_top_reorder::visible_region_objects(self, subject, region.id)
                .or_else(|| {
                    crate::game::library_top_exile::visible_region_objects(self, subject, region.id)
                })
                .or_else(|| {
                    crate::game::plot_library::visible_region_objects(self, subject, region.id)
                })
        {
            return Some(objects);
        }
        if let Some((searching_player, candidates)) = (!crate::game::optional_resolution::is_pending(
            self, subject,
        ) && crate::game::resolution_evaluation::recorded_entry_cards(self, viewer).is_none())
        .then_some(subject)
        .and_then(|subject| {
            crate::game::resolution_object_set_choice::current_library_choice(self, subject)
                .or_else(|| {
                    crate::game::resolution_evaluation::object_selection::current_library_choice(
                        self, subject,
                    )
                    .filter(|(owner, _)| region.scope == RegionScope::Player(*owner))
                    .map(|(_, mut candidates)| {
                        candidates.extend(
                            crate::game::resolution_evaluation::object_selection::earlier_library_picks(
                                self, subject,
                            ),
                        );
                        for card in
                            crate::game::resolution_evaluation::object_selection::looked_at_window(
                                self, viewer,
                            )
                            .into_iter()
                            .flat_map(|(_, window)| window)
                        {
                            if !candidates.contains(&card) {
                                candidates.push(card);
                            }
                        }
                        candidates.retain(|object| {
                            query
                                .object(*object)
                                .is_some_and(|object| object.location.region == region.id)
                        });
                        (in_flight.decision_player, candidates)
                    })
                })
                .or_else(|| crate::game::library_search::current_choice(self, subject))
                .or_else(|| {
                    crate::game::resolution_object_choice::current_library_choice(self, subject)
                })
                .or_else(|| {
                    crate::game::resolution_staged_spell::current_object_choice(self, subject)
                        .map(|(player, candidates, _)| (player, candidates))
                        .filter(|(_, candidates)| {
                            candidates.iter().all(|object| {
                                query
                                    .object(*object)
                                    .is_some_and(|object| object.location.region == region.id)
                            })
                        })
                })
        }) && searching_player == in_flight.decision_player
            && candidates.iter().all(|object| {
                query
                    .object(*object)
                    .is_some_and(|object| object.location.region == region.id)
            })
        {
            return Some(candidates);
        }
        if let Some((searched, candidates)) =
            crate::game::target_hand_search::current_group_choice(self, subject)
                .map(|(player, candidates)| (player, candidates.to_vec()))
                .or_else(|| {
                    crate::game::resolution_evaluation::basic_land_search_choice(self, subject)
                })
            && owner == Some(searched)
            && candidates.iter().all(|object| {
                query
                    .object(*object)
                    .is_some_and(|object| object.location.region == region.id)
            })
        {
            return Some(candidates);
        }
        None
    }

    pub(in crate::game) fn visible_region_objects_cow(
        &self,
        region: crate::state::RegionId,
        viewer: PlayerId,
    ) -> std::borrow::Cow<'_, [ObjectId]> {
        use std::borrow::Cow;
        let query = self.rules_query();
        let Some(region) = query.active_game().regions.get(region) else {
            return Cow::Borrowed(&[]);
        };
        if query.player(viewer).is_none() || region.loose_objects.is_empty() {
            return Cow::Borrowed(&[]);
        }
        let owner = match region.scope {
            RegionScope::Player(player) => Some(player),
            RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(_) => None,
        };
        if region.visibility == VisibilityPolicy::Public
            && matches!(
                region.kind,
                ZoneKind::Battlefield
                    | ZoneKind::Graveyard
                    | ZoneKind::Stack
                    | ZoneKind::Command
                    | ZoneKind::Ante
            )
        {
            return Cow::Borrowed(region.loose_objects.as_slice());
        }
        if region.kind == ZoneKind::Library
            && let Some(objects) =
                self.in_flight_visible_library_objects(query, region, viewer, owner)
        {
            return Cow::Owned(objects);
        }
        // A currently controlled decision may expose the subject's hand even
        // before its resolution commits an object knowledge grant. Keep that
        // temporary access in the current view, outside committed memory.
        // Check owner control before `hand_revealed_to_all` so viewer's own
        // hand avoids querying static restrictions.
        if owner.is_some_and(|player| self.viewer_controls_player(viewer, player))
            && region.visibility == VisibilityPolicy::OwnerOnly
        {
            return Cow::Borrowed(region.loose_objects.as_slice());
        }
        if region.kind == ZoneKind::Hand && self.hand_revealed_to_all(owner) {
            return Cow::Borrowed(region.loose_objects.as_slice());
        }
        let mut visible = self.retained_region_objects(region.id, viewer);
        if let Some(object) = crate::game::land_entry_values::announced(self)
            .or_else(|| crate::game::mode_chooser::shown_card(self, viewer))
            .or_else(|| crate::game::target_chooser::shown_card(self, viewer))
            && region.loose_objects.contains(&object)
            && !visible.contains(&object)
        {
            visible.push(object);
        }
        if region.kind == ZoneKind::Exile {
            visible.retain(|object| {
                query
                    .object(*object)
                    .and_then(|state| state.representation.card_like())
                    .is_none_or(|card| card.face.face_down.is_none())
                    || self
                        .object_knowledge(viewer, *object)
                        .contains(crate::state::KnowledgeMask::DEFINITION)
            });
        }
        if region.kind == ZoneKind::Hand
            && let Some((player, objects)) =
                crate::game::resolution_evaluation::evaluated_hand_inspection(self, viewer)
            && owner == Some(player)
        {
            visible = region
                .loose_objects
                .iter()
                .copied()
                .filter(|object| visible.contains(object) || objects.contains(object))
                .collect();
        }
        // A search of another player's hand shows the searcher the cards that
        // it offers, while it runs (rules 400.2 and 701.23).
        if region.kind == ZoneKind::Hand
            && let Some(in_flight) = self.in_flight.as_ref()
            && in_flight.address == query.address()
            && self.decision_authority(in_flight.decision_player) == Some(viewer)
            && let Some(subject) = in_flight.subject.object_opt()
            && let Some((searched, candidates)) =
                crate::game::resolution_evaluation::object_selection::current_library_choice(
                    self, subject,
                )
            && owner == Some(searched)
        {
            let offered = candidates
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>();
            visible = region
                .loose_objects
                .iter()
                .copied()
                .filter(|object| visible.contains(object) || offered.contains(object))
                .collect();
        }
        if region.kind == ZoneKind::Library && !visible.is_empty() {
            // Retained knowledge may know a member's identity without its
            // position. Keep that fact in the knowledge export, but never
            // render the card as an ordered library row.
            let baseline = region_policy_objects(self, region, owner, viewer);
            let ordered = self.region_order_known(viewer, region);
            visible.retain(|object| {
                ordered
                    || baseline.contains(object)
                    || query
                        .object_knowledge(viewer, *object)
                        .contains(crate::state::KnowledgeMask::POSITION)
            });
        }
        // A search still shows its player the card that it found while the
        // offer to cast that card waits (rule 701.23a). No other player sees
        // it.
        if region.kind == ZoneKind::Library {
            for card in offered_cards_inspection(self, viewer) {
                if region.loose_objects.contains(&card) && !visible.contains(&card) {
                    visible.push(card);
                }
            }
        }
        if region.kind == ZoneKind::Library
            && let Some(player) = owner
            && self.decision_authority(player) == Some(viewer)
            && let Some(top) = region.loose_objects.last()
            && (crate::game::library_top_permission::can_look(self, player)
                || crate::game::library_top_permission::announced_cast(self, viewer, *top))
            && !visible.contains(top)
        {
            visible.push(*top);
        }
        if region.kind == ZoneKind::Library
            && let Some(revealed) = crate::game::skip_replacement::pending_revealed_draws(self)
        {
            for card in revealed {
                if region.loose_objects.contains(&card) && !visible.contains(&card) {
                    visible.push(card);
                }
            }
        }
        if region.kind == ZoneKind::Library
            && let Some((player, objects)) =
                crate::game::resolution_evaluation::evaluated_library_inspection(self, viewer)
            && owner == Some(player)
        {
            // Preserve earlier permitted positions outside the current window.
            visible = region
                .loose_objects
                .iter()
                .copied()
                .filter(|object| visible.contains(object) || objects.contains(object))
                .collect();
        }
        if region.kind == ZoneKind::Library
            && let Some((player, objects)) =
                crate::game::draw_selection_replacement::inspected_library_objects(self, viewer)
            && owner == Some(player)
        {
            visible = region
                .loose_objects
                .iter()
                .copied()
                .filter(|object| visible.contains(object) || objects.contains(object))
                .collect();
        }
        if region.kind == ZoneKind::Hand
            && let Some(object) = self.assisted_card()
            && region.loose_objects.contains(&object)
            && !visible.contains(&object)
        {
            visible.push(object);
        }
        Cow::Owned(visible)
    }

    /// The card of the cast that another player assists with.
    fn assisted_card(&self) -> Option<ObjectId> {
        let cursor = self.in_flight.as_ref()?;
        (cursor.assist.is_some()
            && matches!(
                cursor.subject,
                crate::game::in_flight::InFlightSubject::Cast(_)
                    | crate::game::in_flight::InFlightSubject::CastBack(_)
            ))
        .then(|| cursor.subject.object_opt())
        .flatten()
    }

    pub(in crate::game) fn region_order_known(
        &self,
        viewer: PlayerId,
        region: &crate::state::RegionState,
    ) -> bool {
        self.active_game()
            .knowledge
            .viewers
            .get(&viewer)
            .is_some_and(|knowledge| {
                knowledge.region_grants.iter().any(|grant| {
                    grant.region == region.id
                        && grant.container.is_none()
                        && grant.identity_epoch == region.identity_epoch
                        && grant.facts.contains(crate::state::KnowledgeMask::ORDER)
                        && self.rules_query().duration_active(&grant.duration)
                })
            })
    }

    /// Whether the current static rules reveal this hand to every player.
    pub(in crate::game) fn hand_revealed_to_all(&self, owner: Option<PlayerId>) -> bool {
        owner.is_some_and(|owner| {
            self.rules_query()
                .hand_revealed_to_all(owner)
                .unwrap_or(false)
        })
    }

    /// Objects in a region this recipient may see apart from an in-flight
    /// decision's transient inspection: by region policy, a region grant or
    /// an object grant.
    pub(in crate::game) fn retained_region_objects(
        &self,
        region: crate::state::RegionId,
        viewer: PlayerId,
    ) -> Vec<ObjectId> {
        use crate::state::KnowledgeMask;
        let query = self.rules_query();
        let Some(region) = query.active_game().regions.get(region) else {
            return Vec::new();
        };
        if query.player(viewer).is_none() {
            return Vec::new();
        }
        let owner = match region.scope {
            RegionScope::Player(player) => Some(player),
            RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(_) => None,
        };
        if region.loose_objects.is_empty() {
            return Vec::new();
        }
        if region.visibility == VisibilityPolicy::Public {
            return region.loose_objects.to_vec();
        }
        if owner.is_some_and(|player| {
            viewer == player
                || query.has_controlled_player_knowledge(viewer, player)
                || matches!(query.active_game().decision_authority.get(&player),
                    Some(crate::state::DecisionAuthority::ControlledBy { player: controller, .. })
                        if *controller == viewer)
        }) && region.visibility == VisibilityPolicy::OwnerOnly
        {
            return region.loose_objects.to_vec();
        }
        let baseline = region_policy_objects(self, region, owner, viewer);
        if baseline.len() == region.loose_objects.len() {
            return region.loose_objects.to_vec();
        }
        let required = KnowledgeMask(KnowledgeMask::EXISTENCE.0 | KnowledgeMask::DEFINITION.0);
        let viewer_knowledge = self.active_game().knowledge.viewers.get(&viewer);
        let region_visible = viewer_knowledge.is_some_and(|knowledge| {
            knowledge.region_grants.iter().any(|grant| {
                grant.region == region.id
                    && grant.container.is_none()
                    && grant.identity_epoch == region.identity_epoch
                    && grant.facts.contains(required)
                    && query.duration_active(&grant.duration)
            })
        });
        if region_visible {
            return region.loose_objects.to_vec();
        }
        let has_object_grants = viewer_knowledge.is_some_and(|knowledge| {
            !knowledge.object_grants.is_empty() || !knowledge.component_grants.is_empty()
        });
        if baseline.is_empty()
            && !has_object_grants
            && region.kind != ZoneKind::Battlefield
            && crate::game::mode_chooser::shown_card(self, viewer).is_none()
        {
            return Vec::new();
        }
        region
            .loose_objects
            .iter()
            .copied()
            .filter(|object| {
                baseline.contains(object)
                    || self.object_knowledge(viewer, *object).contains(required)
            })
            .collect()
    }

    #[cold]
    #[inline(never)]
    pub(super) fn project_permanent_details(
        &self,
        projection: &mut ViewerProjection,
        query: &mut crate::game::query::ScopedCharacteristicQuery<'_>,
    ) -> Vec<VisiblePermanentDetail> {
        let rules_query = self.rules_query();
        let vanilla =
            rules_query.has_vanilla_combat_battlefield() && self.state.relations().is_empty();
        let creature_type = self.pack.creature_type();
        self.objects_in(self.location(ZoneKind::Battlefield, None))
            .iter()
            .filter_map(|object| {
                let state = rules_query.object(*object)?;
                let ObjectRole::Permanent(permanent) = &state.role else {
                    return None;
                };
                let (rules_text, rules_text_complete) = if projection.needs_rendered_text() {
                    self.project_rules_text_with_query(*object, state, None, query)
                } else {
                    (Vec::new(), false)
                };
                let (
                    summoning_sick,
                    cant_be_blocked,
                    blocking_restrictions,
                    protection_colors,
                    attachments,
                ) = if vanilla && let Some((face, _)) = rules_query.plain_static_free_face(*object)
                {
                    let is_creature =
                        creature_type.is_some_and(|t| face.type_line.card_types.contains(&t));
                    let sick = is_creature
                        && !rules_query.continuously_controlled_since_controllers_turn(
                            *object,
                            permanent.base_controller,
                        );
                    let fast = (
                        sick,
                        false,
                        Vec::new(),
                        Some(vizier_content_magic::ColorSet::default()),
                        Vec::new(),
                    );
                    if crate::state::verifying_memos() {
                        let slow_sick = self.is_current_creature(*object)
                            && self.controller(*object).is_some_and(|controller| {
                                !self.symbol_costs_ready(*object, controller, None)
                            });
                        let slow_unblock = crate::game::unblockable::cant_be_blocked(self, *object);
                        let slow_restr = self.project_blocking_restrictions(*object);
                        let slow_prot = crate::state::protection_grants(
                            &self.state,
                            self.pack.catalog(),
                            &self.characteristic_rules,
                            *object,
                        )
                        .ok()
                        .map(|grants| {
                            let mut colors = vizier_content_magic::ColorSet::default();
                            for grant in grants {
                                match grant.quality {
                                    crate::state::ProtectionQuality::Color(color) => {
                                        colors.insert(color);
                                    }
                                    crate::state::ProtectionQuality::Multicolored
                                    | crate::state::ProtectionQuality::Artifacts
                                    | crate::state::ProtectionQuality::Instants
                                    | crate::state::ProtectionQuality::Objects(_) => {}
                                }
                            }
                            colors
                        });
                        let slow_att = self.project_attachments(*object, projection);
                        assert_eq!(
                            fast,
                            (slow_sick, slow_unblock, slow_restr, slow_prot, slow_att),
                            "vanilla project_permanent_details disagreed with full path"
                        );
                    }
                    fast
                } else {
                    (
                        self.is_current_creature(*object)
                            && self.controller(*object).is_some_and(|controller| {
                                !self.symbol_costs_ready(*object, controller, None)
                            }),
                        crate::game::unblockable::cant_be_blocked(self, *object),
                        self.project_blocking_restrictions(*object),
                        crate::state::protection_grants(
                            &self.state,
                            self.pack.catalog(),
                            &self.characteristic_rules,
                            *object,
                        )
                        .ok()
                        .map(|grants| {
                            let mut colors = vizier_content_magic::ColorSet::default();
                            for grant in grants {
                                match grant.quality {
                                    crate::state::ProtectionQuality::Color(color) => {
                                        colors.insert(color);
                                    }
                                    crate::state::ProtectionQuality::Multicolored
                                    | crate::state::ProtectionQuality::Artifacts
                                    | crate::state::ProtectionQuality::Instants
                                    | crate::state::ProtectionQuality::Objects(_) => {}
                                }
                            }
                            colors
                        }),
                        self.project_attachments(*object, projection),
                    )
                };
                Some(VisiblePermanentDetail {
                    handle: projection.handle(*object),
                    counters: state
                        .counters
                        .iter()
                        .map(|(kind, amount)| VisibleCounter {
                            kind: kind.0,
                            amount: amount.get(),
                        })
                        .collect(),
                    phased_out: permanent.phased_out,
                    summoning_sick,
                    cant_be_blocked,
                    blocking_restrictions,
                    protection_colors,
                    attachments,
                    rules_text,
                    rules_text_complete,
                })
            })
            .collect()
    }

    fn project_blocking_restrictions(&self, object: ObjectId) -> Vec<String> {
        use vizier_content_magic::StaticRestriction;
        let mut labels = Vec::new();
        for restriction in self.static_restrictions(object).unwrap_or_default() {
            match restriction {
                StaticRestriction::CantBlock => labels.push("Can't block".into()),
                StaticRestriction::CantBeBlockedByWalls => {
                    labels.push("Can't be blocked by Walls".into());
                }
                StaticRestriction::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent => {
                    labels.push(
                        "Can't be blocked unless attacking its owner or a permanent its owner controls"
                            .into(),
                    );
                }
                StaticRestriction::CantBeBlockedByPermanentTypes { permanent_types } => labels
                    .push(format!(
                        "Can't be blocked by {} permanents",
                        permanent_types
                            .iter()
                            .map(|kind| kind.oracle_name())
                            .collect::<Vec<_>>()
                            .join(" or ")
                    )),
                StaticRestriction::CantBeBlockedByColors { colors } => labels.push(format!(
                    "Can't be blocked by {} creatures",
                    colors
                        .iter()
                        .map(|color| match color {
                            vizier_content_magic::ManaColor::White => "white",
                            vizier_content_magic::ManaColor::Blue => "blue",
                            vizier_content_magic::ManaColor::Black => "black",
                            vizier_content_magic::ManaColor::Red => "red",
                            vizier_content_magic::ManaColor::Green => "green",
                            vizier_content_magic::ManaColor::Colorless => "colorless",
                        })
                        .collect::<Vec<_>>()
                        .join(" or ")
                )),
                StaticRestriction::CantBeBlockedByKeyword { keyword } => labels.push(format!(
                    "Can't be blocked by creatures with {}",
                    keyword.oracle_name().to_ascii_lowercase()
                )),
                StaticRestriction::BlockedOnlyByAll => labels.push(
                    "Can't be blocked unless all creatures defending player controls block it"
                        .to_owned(),
                ),
                StaticRestriction::CantBeBlockedExceptByThreeOrMore => {
                    labels.push("Can't be blocked except by three or more creatures".to_owned());
                }
                StaticRestriction::CantBeBlockedByGreaterPower => {
                    labels.push("Can't be blocked by creatures with greater power".to_owned());
                }
                StaticRestriction::CantBeBlockedByMoreThanOne => {
                    labels.push("Can't be blocked by more than one creature".to_owned());
                }
                StaticRestriction::TapPowerBonus { .. }
                | StaticRestriction::AdditionalBlockCapacity { .. }
                | StaticRestriction::BlockCapacityPerEquipment
                | StaticRestriction::CanBlockAnyNumber
                | StaticRestriction::CantAttackUnlessDefenderControlsBasicLand { .. }
                | StaticRestriction::CantAttackOwner
                | StaticRestriction::CantAttackOwnerOrPlaneswalkers
                | StaticRestriction::CantAttackPlayerItAttacked
                | StaticRestriction::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast {
                    ..
                }
                | StaticRestriction::CantActivateAbilities
                | StaticRestriction::MayAssignCombatDamageAsUnblocked
                | StaticRestriction::AttackingPlayerChoosesBlocks
                | StaticRestriction::AttackInChosenDirection(_)
                | StaticRestriction::DefenderAssignsAttackersDamage
                | StaticRestriction::AssignCombatDamageUsingToughness
                | StaticRestriction::LethalDamageUsesPower
                | StaticRestriction::CantBeBlockedByLowerPower
                | StaticRestriction::CantBeBlockedByBlockerPowerAtMost { .. }
                | StaticRestriction::GraveyardExile(_)
                | StaticRestriction::SplitSecond
                | StaticRestriction::TriggerRule
                | StaticRestriction::CastOnlyIf
                | StaticRestriction::HeldAsCast
                | StaticRestriction::FlashIfCondition
                | StaticRestriction::CantAttack
                | StaticRestriction::AttacksEachCombatIfAble
                | StaticRestriction::CantBeBlocked
                | StaticRestriction::BlockableOnlyByWallsOrFlying
                | StaticRestriction::ProtectionFromArtifacts
                | StaticRestriction::ProtectionFromInstants
                | StaticRestriction::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
                    ..
                }
                | StaticRestriction::CanBlockOnlyFlying
                | StaticRestriction::CantBlockAttackerPowerAtLeast { .. }
                | StaticRestriction::CantBlockAttackerColorPowerAtLeast { .. }
                | StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid { .. }
                | StaticRestriction::CantAttackUnlessOtherCreaturesAttack { .. }
                | StaticRestriction::CantBlockUnlessOtherCreaturesBlock { .. }
                | StaticRestriction::DoesNotUntapDuringControllersUntapStep { .. }
                | StaticRestriction::MayChooseNotToUntapSource
                | StaticRestriction::UntapMaximum { .. }
                | StaticRestriction::PlayersSkipUntapSteps
                | StaticRestriction::CantPhaseIn
                | StaticRestriction::CantPhaseOut
                | StaticRestriction::OptionalSkipTurnWhileTapped
                | StaticRestriction::RevealFirstDraw { .. }
                | StaticRestriction::OptionalSkipDrawDuringDrawStep
                | StaticRestriction::SkipDrawDuringDrawStep
                | StaticRestriction::OptionalSkipDrawStepGainLife { .. }
                | StaticRestriction::PlayWithHandRevealed
                | StaticRestriction::ReplaceDrawWithRevealTopCreature
                | StaticRestriction::MaximumHandSize { .. }
                | StaticRestriction::EffectDiscardMayTopdeck
                | StaticRestriction::ControllerDamageKeepsLife
                | StaticRestriction::ControllerGainsLifeFromRadiation
                | StaticRestriction::ControllerHasHexproof
                | StaticRestriction::PlayersHaveHexproof
                | StaticRestriction::ControllerIgnoresOpponentsHexproof
                | StaticRestriction::ControllerIgnoresOpponentsCreatureHexproof
                | StaticRestriction::ControllerHasShroud
                | StaticRestriction::TapOthersForMana { .. }
                | StaticRestriction::ControllerHasProtection(_)
                | StaticRestriction::GraveyardCardsCantBeTargeted
                | StaticRestriction::KeepsUnspentMana { .. }
                | StaticRestriction::UnspentManaBecomes { .. }
                | StaticRestriction::ControllerDevotionBonus { .. }
                | StaticRestriction::AdditionalVote { .. }
                | StaticRestriction::CantLoseForLifeTotal
                | StaticRestriction::ControllerPlaneswalkersKeepZeroLoyalty
                | StaticRestriction::ReplaceGameLossWithBody
                | StaticRestriction::ReplaceActionWithBody { .. }
                | StaticRestriction::PlayersCantGainLife
                | StaticRestriction::OpponentsMustChooseFlagbearer
                | StaticRestriction::DamageRule(_)
                | StaticRestriction::DrawRule(_)
                | StaticRestriction::CountRule(_)
                | StaticRestriction::DyingSourceToLibrary { .. }
                | StaticRestriction::SourceToLibraryShuffled
                | StaticRestriction::SourceLeavesBattlefieldExile
                | StaticRestriction::CountersFollowBetweenZones
                | StaticRestriction::RegeneratesWhenDestroyed
                | StaticRestriction::CountersReplaceDestruction
                | StaticRestriction::RollExtraDie
                | StaticRestriction::ReplaceLifeGain { .. }
                | StaticRestriction::ReplaceLifeGainWithDraw
                | StaticRestriction::RedirectUnblockedCombatDamageToSource
                | StaticRestriction::DamageInterception { .. }
                | StaticRestriction::CantBeBlockedByBlockerPowerAtLeast { .. }
                | StaticRestriction::LandwalkSubtype { .. }
                | StaticRestriction::LandwalkLandQuality(_)
                | StaticRestriction::SnowLandwalkSubtype { .. }
                | StaticRestriction::LandwalkDoesNotApply
                | StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { .. }
                | StaticRestriction::SpellLimitPerTurn { .. }
                | StaticRestriction::DrawLimitPerTurn { .. }
                | StaticRestriction::SkipExtraTurns { .. }
                | StaticRestriction::PlayersCantPlayLands
                | StaticRestriction::LandsCantEnterBattlefield
                | StaticRestriction::FlashWithCleanupSacrifice
                | StaticRestriction::SpellCantBeCountered
                | StaticRestriction::SpellPaidOnlyWith(_)
                | StaticRestriction::ControllerCreatureSpellsCantBeCountered
                | StaticRestriction::DoubleDamageFromControlledOddManaSources
                | StaticRestriction::OpponentsCantCastSpellsDuringControllersTurn
                | StaticRestriction::OpponentsCantCastSpellsWithManaValueAtMost { .. }
                | StaticRestriction::DescribedBlock { .. }
                | StaticRestriction::ByPlayer { .. }
                | StaticRestriction::Prohibition { .. }
                | StaticRestriction::SpellRule { .. }
                | StaticRestriction::CastingAbility(_)
                | StaticRestriction::OpponentsPermanentTypesEnterTapped { .. }
                | StaticRestriction::PermanentsEnterTapped
                | StaticRestriction::PermanentTypesEnterTapped { .. }
                | StaticRestriction::PlayersHandsRevealed
                | StaticRestriction::OpponentsHandsRevealed
                | StaticRestriction::PlayersTopCardsRevealed
                | StaticRestriction::RevealedDrawDeniableForLife { .. }
                | StaticRestriction::IncreaseLifeGain { .. }
                | StaticRestriction::MultiplyLifeGain { .. }
                | StaticRestriction::OpponentDiscardToBattlefield { .. }
                | StaticRestriction::Dredge { .. }
                | StaticRestriction::DamageSourceColorOverride { .. }
                | StaticRestriction::AuraSacrificeForIndestructible
                | StaticRestriction::EnchantedCreatureWouldDieReturnToHand => {}
            }
        }
        if crate::state::blockable_only_by_walls(
            &self.state,
            self.pack.catalog(),
            &self.characteristic_rules,
            object,
        )
        .unwrap_or(false)
        {
            labels.push("Can be blocked only by Walls".into());
        }
        for types in crate::state::cant_be_blocked_by_permanent_types(
            &self.state,
            self.pack.catalog(),
            &self.characteristic_rules,
            object,
        )
        .unwrap_or_default()
        {
            labels.push(format!(
                "Can't be blocked by {} permanents",
                types
                    .iter()
                    .map(|kind| kind.oracle_name())
                    .collect::<Vec<_>>()
                    .join(" or ")
            ));
        }
        for color in crate::state::cant_be_blocked_by_colors(
            &self.state,
            self.pack.catalog(),
            &self.characteristic_rules,
            object,
        )
        .unwrap_or_default()
        {
            labels.push(format!(
                "Can't be blocked by {} creatures",
                match color {
                    vizier_content_magic::ManaColor::White => "white",
                    vizier_content_magic::ManaColor::Blue => "blue",
                    vizier_content_magic::ManaColor::Black => "black",
                    vizier_content_magic::ManaColor::Red => "red",
                    vizier_content_magic::ManaColor::Green => "green",
                    vizier_content_magic::ManaColor::Colorless => "colorless",
                }
            ));
        }
        labels.sort();
        labels.dedup();
        labels
    }

    pub(super) fn project_rules_text(
        &self,
        object: ObjectId,
        state: &crate::state::ObjectState,
        stack_ability: Option<vizier_content_magic::AbilityDefId>,
    ) -> (Vec<VisibleRulesTextBlock>, bool) {
        self.project_rules_text_with_query(
            object,
            state,
            stack_ability,
            &mut self.characteristic_query(),
        )
    }

    fn project_rules_text_with_query(
        &self,
        object: ObjectId,
        state: &crate::state::ObjectState,
        stack_ability: Option<vizier_content_magic::AbilityDefId>,
        query: &mut crate::game::query::ScopedCharacteristicQuery<'_>,
    ) -> (Vec<VisibleRulesTextBlock>, bool) {
        let Some(card_like) = state.representation.card_like() else {
            return (Vec::new(), false);
        };
        if card_like.face.face_down.is_some() {
            return (Vec::new(), true);
        }
        let Ok(current) = query.derive_shared(object) else {
            return (Vec::new(), false);
        };
        self.project_characteristic_rules_text(state, &current, stack_ability)
    }

    pub(in crate::game) fn project_characteristic_rules_text(
        &self,
        state: &crate::state::ObjectState,
        current: &crate::state::CurrentCharacteristics,
        stack_ability: Option<vizier_content_magic::AbilityDefId>,
    ) -> (Vec<VisibleRulesTextBlock>, bool) {
        let substitutions = current
            .text_substitutions
            .iter()
            .copied()
            .map(project_substitution)
            .collect::<Vec<_>>();
        let renderer = RulesTextRenderer::new(self.pack.catalog(), ReminderPolicy::None);
        let stack_ability = stack_ability.as_ref().map(std::slice::from_ref);
        let abilities: &[vizier_content_magic::AbilityDefId] =
            stack_ability.unwrap_or(current.abilities.as_slice());
        let keywords: &[vizier_content_magic::KeywordAbilityId] = if stack_ability.is_some() {
            &[]
        } else {
            current.keywords.as_slice()
        };
        let report = self
            .rules_text_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .render_current(
                self.pack.canonical_hash(),
                &renderer,
                current.name,
                abilities,
                keywords,
                &substitutions,
            );
        crate::game::player_view_render::render_report(self.pack.catalog(), &report, |source| {
            rules_text_provenance(self.pack.catalog(), state, source)
        })
    }

    pub(super) fn project_attachments(
        &self,
        permanent: ObjectId,
        projection: &mut ViewerProjection,
    ) -> Vec<u64> {
        self.rules_query()
            .attachments(permanent)
            .into_iter()
            .map(|object| projection.handle(object))
            .collect()
    }

    pub(super) fn project_combat(
        &self,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleCombat> {
        self.active_flow()
            .combat
            .as_ref()
            .map(|combat| VisibleCombat {
                id: combat.id.0,
                stage: combat.stage,
                defenders: combat.defending_players.clone(),
                attackers: combat
                    .attackers
                    .iter()
                    .map(|value| VisibleAttacker {
                        attack_defender: value.current_defender.as_ref().and_then(|defender| {
                            crate::game::attack_defenders::project(defender, projection)
                        }),
                        attacker: projection.handle(value.attacker),
                        defender: value.defending_player,
                        band: value.band.map(|band| band.0),
                    })
                    .collect(),
                blockers: combat
                    .blockers
                    .iter()
                    .map(|value| VisibleBlocker {
                        blocker: projection.handle(value.blocker),
                        attackers: value
                            .attackers
                            .iter()
                            .map(|object| projection.handle(*object))
                            .collect(),
                    })
                    .collect(),
            })
    }

    pub(in crate::game) fn project_terminal(&self) -> Option<VisibleTerminal> {
        let MatchStatus::Ended {
            outcomes, reason, ..
        } = &self.state.status
        else {
            return None;
        };
        Some(VisibleTerminal {
            winners: outcomes
                .iter()
                .filter(|outcome| outcome.result == WinLossDraw::Win)
                .map(|outcome| outcome.player)
                .collect(),
            reason: *reason,
        })
    }
}

impl<'a> crate::game::query::RulesQuery<'a> {
    /// The shared static visibility decision for both projection and durable
    /// knowledge. Live restrictions already account for their guards and layers.
    fn hand_revealed_to_all(self, owner: PlayerId) -> Result<bool, crate::game::EngineFault> {
        use vizier_content_magic::StaticRestriction;
        let restrictions = self.live_static_restrictions()?;
        Ok(restrictions
            .iter()
            .any(|restriction| match restriction.restriction {
                StaticRestriction::PlayWithHandRevealed => restriction.you(self) == Some(owner),
                StaticRestriction::PlayersHandsRevealed => true,
                StaticRestriction::OpponentsHandsRevealed => restriction
                    .you(self)
                    .is_some_and(|controller| self.players_are_opponents(controller, owner)),
                StaticRestriction::IncreaseLifeGain { .. }
                | StaticRestriction::MultiplyLifeGain { .. }
                | StaticRestriction::OpponentDiscardToBattlefield { .. }
                | StaticRestriction::Dredge { .. }
                | StaticRestriction::TapPowerBonus { .. }
                | StaticRestriction::AdditionalBlockCapacity { .. }
                | StaticRestriction::BlockCapacityPerEquipment
                | StaticRestriction::CanBlockAnyNumber
                | StaticRestriction::CantAttackUnlessDefenderControlsBasicLand { .. }
                | StaticRestriction::CantAttackOwner
                | StaticRestriction::CantAttackOwnerOrPlaneswalkers
                | StaticRestriction::CantAttackPlayerItAttacked
                | StaticRestriction::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast {
                    ..
                }
                | StaticRestriction::CantActivateAbilities
                | StaticRestriction::BlockedOnlyByAll
                | StaticRestriction::CantBeBlockedExceptByThreeOrMore
                | StaticRestriction::CantBeBlockedByMoreThanOne
                | StaticRestriction::CantBeBlockedByGreaterPower
                | StaticRestriction::MayAssignCombatDamageAsUnblocked
                | StaticRestriction::AttackingPlayerChoosesBlocks
                | StaticRestriction::AttackInChosenDirection(_)
                | StaticRestriction::DefenderAssignsAttackersDamage
                | StaticRestriction::PlayersTopCardsRevealed
                | StaticRestriction::AssignCombatDamageUsingToughness
                | StaticRestriction::LethalDamageUsesPower
                | StaticRestriction::CantBeBlockedByLowerPower
                | StaticRestriction::CantBeBlockedByBlockerPowerAtMost { .. }
                | StaticRestriction::GraveyardExile(_)
                | StaticRestriction::SplitSecond
                | StaticRestriction::TriggerRule
                | StaticRestriction::CastOnlyIf
                | StaticRestriction::HeldAsCast
                | StaticRestriction::FlashIfCondition
                | StaticRestriction::CantAttack
                | StaticRestriction::AttacksEachCombatIfAble
                | StaticRestriction::CantBeBlocked
                | StaticRestriction::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent
                | StaticRestriction::CantBeBlockedByWalls
                | StaticRestriction::BlockableOnlyByWallsOrFlying
                | StaticRestriction::ProtectionFromArtifacts
                | StaticRestriction::ProtectionFromInstants
                | StaticRestriction::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
                    ..
                }
                | StaticRestriction::CantBlock
                | StaticRestriction::CanBlockOnlyFlying
                | StaticRestriction::CantBlockAttackerPowerAtLeast { .. }
                | StaticRestriction::CantBlockAttackerColorPowerAtLeast { .. }
                | StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid { .. }
                | StaticRestriction::CantAttackUnlessOtherCreaturesAttack { .. }
                | StaticRestriction::CantBlockUnlessOtherCreaturesBlock { .. }
                | StaticRestriction::DoesNotUntapDuringControllersUntapStep { .. }
                | StaticRestriction::MayChooseNotToUntapSource
                | StaticRestriction::UntapMaximum { .. }
                | StaticRestriction::PlayersSkipUntapSteps
                | StaticRestriction::CantPhaseIn
                | StaticRestriction::CantPhaseOut
                | StaticRestriction::OptionalSkipTurnWhileTapped
                | StaticRestriction::RevealFirstDraw { .. }
                | StaticRestriction::OptionalSkipDrawDuringDrawStep
                | StaticRestriction::SkipDrawDuringDrawStep
                | StaticRestriction::OptionalSkipDrawStepGainLife { .. }
                | StaticRestriction::ReplaceDrawWithRevealTopCreature
                | StaticRestriction::MaximumHandSize { .. }
                | StaticRestriction::EffectDiscardMayTopdeck
                | StaticRestriction::ControllerDamageKeepsLife
                | StaticRestriction::ControllerGainsLifeFromRadiation
                | StaticRestriction::ControllerHasHexproof
                | StaticRestriction::PlayersHaveHexproof
                | StaticRestriction::ControllerIgnoresOpponentsHexproof
                | StaticRestriction::ControllerIgnoresOpponentsCreatureHexproof
                | StaticRestriction::ControllerHasShroud
                | StaticRestriction::TapOthersForMana { .. }
                | StaticRestriction::ControllerHasProtection(_)
                | StaticRestriction::GraveyardCardsCantBeTargeted
                | StaticRestriction::KeepsUnspentMana { .. }
                | StaticRestriction::UnspentManaBecomes { .. }
                | StaticRestriction::ControllerDevotionBonus { .. }
                | StaticRestriction::AdditionalVote { .. }
                | StaticRestriction::CantLoseForLifeTotal
                | StaticRestriction::ControllerPlaneswalkersKeepZeroLoyalty
                | StaticRestriction::ReplaceGameLossWithBody
                | StaticRestriction::ReplaceActionWithBody { .. }
                | StaticRestriction::PlayersCantGainLife
                | StaticRestriction::OpponentsMustChooseFlagbearer
                | StaticRestriction::DamageRule(_)
                | StaticRestriction::DrawRule(_)
                | StaticRestriction::CountRule(_)
                | StaticRestriction::DyingSourceToLibrary { .. }
                | StaticRestriction::SourceToLibraryShuffled
                | StaticRestriction::SourceLeavesBattlefieldExile
                | StaticRestriction::CountersFollowBetweenZones
                | StaticRestriction::RegeneratesWhenDestroyed
                | StaticRestriction::CountersReplaceDestruction
                | StaticRestriction::RollExtraDie
                | StaticRestriction::ReplaceLifeGain { .. }
                | StaticRestriction::ReplaceLifeGainWithDraw
                | StaticRestriction::RedirectUnblockedCombatDamageToSource
                | StaticRestriction::DamageInterception { .. }
                | StaticRestriction::CantBeBlockedByPermanentTypes { .. }
                | StaticRestriction::CantBeBlockedByBlockerPowerAtLeast { .. }
                | StaticRestriction::CantBeBlockedByColors { .. }
                | StaticRestriction::CantBeBlockedByKeyword { .. }
                | StaticRestriction::LandwalkSubtype { .. }
                | StaticRestriction::LandwalkLandQuality(_)
                | StaticRestriction::SnowLandwalkSubtype { .. }
                | StaticRestriction::LandwalkDoesNotApply
                | StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { .. }
                | StaticRestriction::SpellLimitPerTurn { .. }
                | StaticRestriction::DrawLimitPerTurn { .. }
                | StaticRestriction::SkipExtraTurns { .. }
                | StaticRestriction::PlayersCantPlayLands
                | StaticRestriction::LandsCantEnterBattlefield
                | StaticRestriction::FlashWithCleanupSacrifice
                | StaticRestriction::SpellCantBeCountered
                | StaticRestriction::SpellPaidOnlyWith(_)
                | StaticRestriction::ControllerCreatureSpellsCantBeCountered
                | StaticRestriction::DoubleDamageFromControlledOddManaSources
                | StaticRestriction::OpponentsCantCastSpellsDuringControllersTurn
                | StaticRestriction::OpponentsCantCastSpellsWithManaValueAtMost { .. }
                | StaticRestriction::DescribedBlock { .. }
                | StaticRestriction::ByPlayer { .. }
                | StaticRestriction::Prohibition { .. }
                | StaticRestriction::SpellRule { .. }
                | StaticRestriction::CastingAbility(_)
                | StaticRestriction::OpponentsPermanentTypesEnterTapped { .. }
                | StaticRestriction::PermanentsEnterTapped
                | StaticRestriction::PermanentTypesEnterTapped { .. }
                | StaticRestriction::RevealedDrawDeniableForLife { .. }
                | StaticRestriction::DamageSourceColorOverride { .. }
                | StaticRestriction::AuraSacrificeForIndestructible
                | StaticRestriction::EnchantedCreatureWouldDieReturnToHand => false,
            }))
    }

    /// Record one viewer's previously unrecorded observations of a hand that
    /// is currently public. Grants are tied to the existing object incarnation;
    /// ordinary zone and randomization invalidation still applies.
    pub(in crate::game) fn next_revealed_hand_grant(
        state: &'a crate::state::MagicState,
        pack: &'a crate::CardPack,
        rules: &'a crate::state::CharacteristicRules,
    ) -> Result<Option<crate::state::MagicEventKind>, crate::game::EngineFault> {
        use crate::state::{Duration, KnowledgeMask, RuleTag, RulesSource};
        let Ok(query) = Self::for_flow(state, state.active_flow_address(), pack, rules) else {
            return Ok(None);
        };
        let players = query.participating_players();
        let facts = KnowledgeMask(
            KnowledgeMask::EXISTENCE.0 | KnowledgeMask::DEFINITION.0 | KnowledgeMask::FACE.0,
        );
        for owner in &players {
            if !query.hand_revealed_to_all(*owner)? {
                continue;
            }
            let hand = query.location(ZoneKind::Hand, Some(*owner));
            for viewer in &players {
                if viewer == owner {
                    continue;
                }
                let cards = query
                    .objects_in(hand)
                    .iter()
                    .copied()
                    // A face-down or non-card object is not a visible card row.
                    // Do not turn this hand rule into authority to inspect it.
                    .filter(|object| {
                        query.object(*object).is_some_and(|state| {
                            !state.is_token()
                                && state
                                    .representation
                                    .card_like()
                                    .is_some_and(|card| card.face.face_down.is_none())
                        })
                    })
                    .filter(|object| {
                        !query
                            .active_game()
                            .knowledge
                            .viewers
                            .get(viewer)
                            .is_some_and(|knowledge| {
                                knowledge.object_grants.iter().any(|grant| {
                                    grant.object == *object
                                        && grant.duration == Duration::Permanent
                                        && grant.facts.contains(facts)
                                        && query.duration_active(&grant.duration)
                                })
                            })
                    })
                    .collect::<Vec<_>>();
                if !cards.is_empty() {
                    return Ok(super::super::knowledge::objects_mutations_with(
                        query,
                        &RulesSource::Rule(RuleTag(400)),
                        &[*viewer],
                        &cards,
                        &super::super::knowledge::ObjectKnowledgeSpec {
                            facts,
                            duration: Duration::Permanent,
                        },
                    )?
                    .into_iter()
                    .next());
                }
            }
        }
        Ok(None)
    }
}

pub(in crate::game) fn project_substitution(value: TextWordSubstitution) -> RulesTextSubstitution {
    match value {
        TextWordSubstitution::BasicLandType { from, to } => {
            RulesTextSubstitution::BasicLandType { from, to }
        }
        TextWordSubstitution::Color { from, to } => RulesTextSubstitution::Color {
            from: project_color(from),
            to: project_color(to),
        },
    }
}

const fn project_color(value: Color) -> vizier_content_magic::ManaColor {
    match value {
        Color::White => vizier_content_magic::ManaColor::White,
        Color::Blue => vizier_content_magic::ManaColor::Blue,
        Color::Black => vizier_content_magic::ManaColor::Black,
        Color::Red => vizier_content_magic::ManaColor::Red,
        Color::Green => vizier_content_magic::ManaColor::Green,
    }
}

/// The cards of an offer to cast that waits, for the player who got it, and
/// the commanders that their owner is asked about (rule 903.9b). A card that
/// a search found is still in its library then.
pub(in crate::game) fn offered_cards_inspection(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Vec<ObjectId> {
    let query = engine.rules_query();
    if engine
        .in_flight
        .as_ref()
        .is_none_or(|in_flight| in_flight.address != query.address())
    {
        return Vec::new();
    }
    if let Some((owner, question)) = crate::game::commander_redirect::pending_choice(engine) {
        return if engine.decision_authority(owner) == Some(viewer) {
            question.candidates
        } else {
            Vec::new()
        };
    }
    crate::game::resolution_evaluation::draw_cast::instruction(engine)
        .filter(|request| {
            request.offer.is_some() && engine.decision_authority(request.player) == Some(viewer)
        })
        .map_or_else(Vec::new, |request| request.drawn.clone())
}

fn region_policy_objects<'a>(
    engine: &MagicEngine,
    region: &'a crate::state::RegionState,
    owner: Option<PlayerId>,
    viewer: PlayerId,
) -> &'a [ObjectId] {
    let visibility = if region.kind == ZoneKind::Library
        && owner
            .is_some_and(|owner| crate::game::library_top_permission::reveals_top(engine, owner))
    {
        match region.visibility {
            VisibilityPolicy::Public => VisibilityPolicy::Public,
            VisibilityPolicy::OwnerOnly if owner == Some(viewer) => VisibilityPolicy::OwnerOnly,
            VisibilityPolicy::OwnerOnly
            | VisibilityPolicy::Hidden
            | VisibilityPolicy::TopPublic => VisibilityPolicy::TopPublic,
        }
    } else {
        region.visibility
    };
    vizier_engine::region_visibility::visible_objects(
        &region.loose_objects,
        region.order,
        visibility,
        owner,
        viewer,
    )
}

/// A library card's ordered identity can also be public by zone policy,
/// without an individual knowledge grant.
pub(in crate::game) fn library_position_visible_by_policy(
    region: &crate::state::RegionState,
    viewer: PlayerId,
    index: usize,
) -> bool {
    if region.kind != ZoneKind::Library || index >= region.loose_objects.len() {
        return false;
    }
    match region.visibility {
        VisibilityPolicy::Public => true,
        VisibilityPolicy::OwnerOnly => region.scope == RegionScope::Player(viewer),
        VisibilityPolicy::TopPublic => match region.order {
            RegionOrder::TopAtStart => index == 0,
            RegionOrder::Unordered | RegionOrder::TopAtEnd | RegionOrder::Cyclic => {
                index + 1 == region.loose_objects.len()
            }
        },
        VisibilityPolicy::Hidden => false,
    }
}
