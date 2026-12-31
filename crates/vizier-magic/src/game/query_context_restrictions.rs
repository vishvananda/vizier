use super::RulesQuery;
use crate::game::query::TargetingContext;
use crate::game::{EngineFault, protection, targeting_restriction};
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use vizier_content_magic::StaticRestriction;
use vizier_core::ObjectId;

impl RulesQuery<'_> {
    pub(in crate::game) fn memoized_activation_trigger_sources(
        &self,
        scan: impl FnOnce() -> Vec<ObjectId>,
    ) -> std::sync::Arc<[ObjectId]> {
        crate::game::payment_memo::activation_trigger_sources(self.state, self.address(), scan)
    }

    /// The rules that static contributions give to this object.
    pub(in crate::game) fn contributed_restrictions(
        &self,
        object: ObjectId,
    ) -> Result<Vec<vizier_content_magic::StaticRestriction>, EngineFault> {
        crate::state::combat_participation_restrictions(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            object,
        )
        .map_err(|_| EngineFault::Characteristics)
    }

    /// The current characteristic used to determine lethal damage for this object.
    pub(in crate::game) fn lethal_damage_threshold(
        &self,
        object: ObjectId,
        power: Option<vizier_core::CheckedI64>,
        toughness: Option<vizier_core::CheckedI64>,
    ) -> Result<Option<vizier_core::CheckedI64>, EngineFault> {
        let uses_power = self
            .contributed_restrictions(object)?
            .contains(&StaticRestriction::LethalDamageUsesPower);
        Ok(lethal_threshold(uses_power, power, toughness))
    }

    pub(in crate::game) fn attach_only_to_rules(
        &self,
        object: ObjectId,
    ) -> Result<Vec<(vizier_rules::ObjectPredicate, Vec<String>)>, EngineFault> {
        crate::state::attach_only_to(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            object,
        )
        .map_err(|_| EngineFault::Characteristics)
    }

    /// The active flow shares the existing revision-fenced restriction memo
    /// with payment. A query for a different flow derives its own live rules.
    pub(in crate::game) fn has_live_static_restriction(
        &self,
        restriction: &vizier_content_magic::StaticRestriction,
    ) -> Result<bool, EngineFault> {
        use crate::game::payment_memo;

        if !crate::state::verifying_memos() && self.has_observer_free_battlefield() {
            return Ok(false);
        }
        let is_active = self.address() == self.state.active_flow_address();
        let contains = |live: &[crate::game::turn::LiveStaticRestriction]| {
            live.iter().any(|row| row.restriction == *restriction)
        };
        if is_active
            && let Some(found) = payment_memo::has_live_static_restriction(self.state, restriction)
        {
            if crate::state::verifying_memos() {
                crate::state::check_memo(
                    "live static restriction presence",
                    &found,
                    &contains(&self.live_static_restrictions()?),
                );
            }
            return Ok(found);
        }
        let live = self.live_static_restrictions()?;
        Ok(contains(&live))
    }

    pub(in crate::game) fn can_attach_equipment(
        &self,
        equipment: ObjectId,
        creature: ObjectId,
    ) -> bool {
        if equipment == creature {
            return false;
        }
        let permanent = |object| {
            self.state.objects().get(object)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(ref permanent) if !permanent.phased_out))
        };
        if !permanent(equipment) || !permanent(creature) {
            return false;
        }
        if crate::game::object_change::prohibited(
            *self,
            creature,
            vizier_rules::ObjectChange::BecomeEquipped,
        ) {
            return false;
        }
        if !crate::game::protection::protection_prevents_attachment(
            self.state,
            self.pack,
            self.characteristic_rules,
            creature,
            equipment,
        )
        .is_ok_and(|protected| !protected)
        {
            return false;
        }
        if !crate::game::object_change::can_attach_to(*self, equipment, creature) {
            return false;
        }
        let Ok(mut equipment_characteristics) = crate::state::derive_characteristics_shared(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            equipment,
        ) else {
            return false;
        };
        let Ok(creature) = crate::state::derive_characteristics_shared(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            creature,
        ) else {
            return false;
        };
        if crate::state::characteristics::reconfigure::has_reconfigure(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            equipment,
        ) {
            crate::state::characteristics::reconfigure::remove_creature(
                self.pack.catalog(),
                std::sync::Arc::make_mut(&mut equipment_characteristics),
            );
        }
        crate::game::equipment_attachment::legal_type_relationship(
            self.pack,
            &equipment_characteristics.type_line,
            &creature.type_line,
        )
    }

    /// Attachment legality omits targeting restrictions such as hexproof and shroud.
    pub(in crate::game) fn can_attach_aura(
        &self,
        aura: vizier_core::ObjectId,
        target: vizier_core::ObjectId,
    ) -> bool {
        let permanent = |id| {
            self.object(id).is_some_and(|object| {
            matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out)
        })
        };
        if aura == target || !permanent(aura) || !permanent(target) {
            return false;
        }
        let mut ability = self.aura_spell_ability(aura);
        if ability.is_none() && crate::game::licid::active(self.state, aura) {
            ability = self
                .current_characteristics_shared(aura)
                .ok()
                .and_then(|current| {
                    current
                        .abilities
                        .iter()
                        .filter_map(|id| self.pack.catalog().ability(*id))
                        .find(|definition| {
                            definition
                                .traits
                                .contains(&vizier_content_magic::AbilityTrait::AuraSpell)
                        })
                });
        }
        let Some(enchant) = ability.and_then(|ability| ability.targets.first()) else {
            return false;
        };
        crate::game::state_based::aura_target_legal(
            self.state,
            crate::game::query_environment::RulesEnvironment::new(
                self.pack,
                self.characteristic_rules,
                self.cost_regions,
            )
            .answering(self.mill_answers),
            aura,
            &enchant.predicate,
            crate::state::RelationEndpoint::Object(target),
            false,
        )
        .is_ok_and(|legal| legal)
    }

    /// Whether `attachment` can be attached to the permanent `host`: an Aura
    /// by its enchant ability, an Equipment or a Fortification by the type of
    /// the host (rules 301.5c, 301.6 and 303.4c).
    pub(in crate::game) fn can_host(
        &self,
        host: vizier_core::ObjectId,
        attachment: vizier_core::ObjectId,
    ) -> bool {
        let Ok(attached) = self.current_characteristics_shared(attachment) else {
            return false;
        };
        let aura = self.pack.catalog().registries.subtypes.id_for("Aura");
        if aura.is_some_and(|aura| attached.type_line.subtypes.contains(&aura)) {
            return self.can_attach_aura(attachment, host);
        }
        // It reads the types of both, and an Equipment with reconfigure is no
        // creature as it becomes attached (rule 702.151b).
        self.can_attach_equipment(attachment, host)
    }

    pub(in crate::game) fn prevent_protected_damage(
        &self,
        damage: crate::state::DamageEvent,
    ) -> Result<Option<crate::state::DamageEvent>, EngineFault> {
        for assignment in &damage.assignments {
            self.reference_object(&assignment.source)
                .ok_or(EngineFault::Characteristics)?;
            for recipient in &assignment.recipients {
                let allowed = match recipient {
                    crate::state::DamageRecipient::Player { game, player, .. } => {
                        *game == self.address().game && self.player(*player).is_some()
                    }
                    crate::state::DamageRecipient::Object { object, .. } => {
                        self.object(*object).is_some()
                    }
                };
                if !allowed {
                    return Err(EngineFault::ProgramEvaluation);
                }
            }
        }
        if damage
            .prevention
            .iter()
            .filter_map(crate::state::DamagePrevention::shield)
            .any(|result| self.effect(result.effect).is_none())
        {
            return Err(EngineFault::ProgramEvaluation);
        }
        protection::prevent_damage(*self, self.state, damage)
    }

    pub(in crate::game) fn controller_change_prohibited(
        &self,
        target: ObjectId,
        controller: vizier_core::PlayerId,
    ) -> Result<bool, EngineFault> {
        self.object(target).ok_or(EngineFault::Characteristics)?;
        self.player(controller).ok_or(EngineFault::TriggerPlayer)?;
        crate::state::controller_change_to_other_player_prohibited(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            target,
            controller,
        )
        .map_err(|_| EngineFault::Characteristics)
    }

    /// Whether `target` is a card in a graveyard while a rule bans targeting
    /// there. Only a release with such a rule scans the permanents: one pass
    /// over their abilities for each player.
    fn banned_graveyard_target(&self, target: ObjectId) -> bool {
        self.pack.rules_graveyard_cards()
            && self.object(target).is_some_and(|object| {
                self.state
                    .instances
                    .get(object.game)
                    .and_then(|instance| instance.regions.get(object.location.region))
                    .is_some_and(|region| region.kind == ZoneKind::Graveyard)
            })
            && self.participating_players().into_iter().any(|player| {
                crate::game::loss::has_restriction(
                    *self,
                    player,
                    &StaticRestriction::GraveyardCardsCantBeTargeted,
                )
                .unwrap_or(true)
            })
    }

    pub(in crate::game) fn allows_targeting(
        &self,
        target: ObjectId,
        source: &ObjectReference,
        context: TargetingContext,
    ) -> bool {
        if self.object(target).is_none() || self.reference_object(source).is_none() {
            return false;
        }
        if self.banned_graveyard_target(target) {
            return false;
        }
        if !crate::state::verifying_memos()
            && self
                .object(target)
                .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
            && self.has_observer_free_battlefield()
        {
            // A plain permanent has no protection, shroud, hexproof or
            // targeting restriction, and no external source can grant one.
            return true;
        }
        if self.graveyard_cards_keep_out_targets(target) {
            return false;
        }
        if self.prevents_keyword_targeting(target, source, context) {
            return false;
        }
        if context
            .source_controller
            .or_else(|| self.source_controller_for_targeting(source))
            .is_some_and(|player| targeting_restriction::kept_out(self, target, player))
        {
            return false;
        }
        if context.ability_kind == Some(vizier_content_magic::AbilityKind::Spell)
            && targeting_restriction::colored_spell_kept_out(
                self,
                self.state,
                target,
                source,
                context
                    .source_controller
                    .or_else(|| self.source_controller_for_targeting(source)),
            )
            .unwrap_or(true)
        {
            return false;
        }
        if context.ability_kind == Some(vizier_content_magic::AbilityKind::Spell) {
            protection::protected_from_announced_spell(
                self.state,
                self.pack,
                self.characteristic_rules,
                target,
                context.source_colors,
                source,
            )
        } else {
            context.source_colors.map_or_else(
                || {
                    protection::protected_from_source(
                        self.state,
                        self.pack,
                        self.characteristic_rules,
                        target,
                        source,
                    )
                },
                |colors| {
                    protection::protected_from_qualities(
                        self.state,
                        self.pack,
                        self.characteristic_rules,
                        target,
                        colors,
                        protection::ProtectionSource::Object(source),
                    )
                },
            )
        }
        .is_ok_and(|protected| !protected)
            && context.ability_kind.is_none_or(|kind| {
                targeting_restriction::prevents_targeting(
                    self.state,
                    self.pack,
                    self.characteristic_rules,
                    target,
                    source,
                    kind,
                )
                .is_ok_and(|prevented| !prevented)
                    && targeting_restriction::described_prevents(
                        self,
                        self.state,
                        target,
                        source,
                        kind,
                        context
                            .source_controller
                            .or_else(|| self.source_controller_for_targeting(source)),
                        || self.ignores_hexproof_of(target, source, context),
                    )
                    .is_ok_and(|prevented| !prevented)
            })
    }

    /// "Cards in graveyards can't be the targets of spells or abilities"
    /// (rule 115.4). The rule is looked up by its act in the live rules, and
    /// only for a target in a graveyard. A rule that cannot be read forbids.
    fn graveyard_cards_keep_out_targets(&self, target: ObjectId) -> bool {
        let in_graveyard = self.object(target).is_some_and(|object| {
            crate::state::static_zone_of(self.state, object)
                == Some(vizier_content_magic::StaticZones::GRAVEYARD)
        });
        in_graveyard
            && self
                .has_live_static_restriction(
                    &vizier_content_magic::StaticRestriction::Prohibition {
                        act: vizier_rules::ProhibitedAct::TargetedInGraveyards,
                        predicate: None,
                        words: Vec::new(),
                    },
                )
                .unwrap_or(true)
    }

    fn prevents_keyword_targeting(
        &self,
        target: ObjectId,
        source: &ObjectReference,
        context: TargetingContext,
    ) -> bool {
        if !matches!(
            self.object(target).map(|object| &object.role),
            Some(ObjectRole::Permanent(_))
        ) {
            return false;
        }
        let Ok(current) = self.current_characteristics(target) else {
            return false;
        };
        let keywords = &self.pack.catalog().registries.keywords;
        if keywords
            .id_for("Shroud")
            .is_some_and(|id| current.keywords.contains(&id))
            && !context
                .source_controller
                .or_else(|| self.source_controller_for_targeting(source))
                .is_some_and(|player| {
                    crate::game::live_rules::shroud_ignoring_players(*self, target)
                        .any(|ignoring| ignoring == player)
                })
        {
            return true;
        }
        let opposing = context
            .source_controller
            .or_else(|| self.source_controller_for_targeting(source))
            .zip(self.controller(target))
            .is_some_and(|(source, target)| self.players_are_opponents(source, target));
        let hexproof = opposing
            && (keywords
                .id_for("Hexproof")
                .is_some_and(|id| current.keywords.contains(&id))
                || self.qualified_hexproof_prevents_targeting(
                    &current.keywords,
                    source,
                    context.source_colors,
                ));
        hexproof && !self.ignores_hexproof_of(target, source, context)
    }

    /// Whether the controller of the targeting spell or ability has a rule
    /// that ignores the hexproof of `target`. Asked only when hexproof would
    /// keep it out. A rule that cannot be read ignores nothing.
    fn ignores_hexproof_of(
        &self,
        target: ObjectId,
        source: &ObjectReference,
        context: TargetingContext,
    ) -> bool {
        let Some(controller) = context
            .source_controller
            .or_else(|| self.source_controller_for_targeting(source))
        else {
            return false;
        };
        // A resolved effect gives the player a rule over creatures.
        if self
            .object_has_permanent_type(target, vizier_content_magic::PermanentType::Creature)
            .is_ok_and(|creature| creature)
            && crate::game::loss::has_restriction(
                *self,
                controller,
                &vizier_content_magic::StaticRestriction::ControllerIgnoresOpponentsCreatureHexproof,
            )
            .is_ok_and(|present| present)
        {
            return true;
        }
        crate::state::ignored_hexproof_controllers(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            target,
        )
        .is_ok_and(|players| players.contains(&controller))
    }

    fn source_controller_for_targeting(
        &self,
        source: &ObjectReference,
    ) -> Option<vizier_core::PlayerId> {
        match source {
            ObjectReference::Live(object) => self.controller(*object),
            ObjectReference::LastKnown(id) => match &self.last_known(*id)?.object.role {
                ObjectRole::Permanent(permanent) => Some(permanent.base_controller),
                ObjectRole::Spell(spell) => Some(spell.controller),
                ObjectRole::StackAbility(ability) => Some(ability.controller),
                ObjectRole::InherentAbility(ability) => Some(ability.controller),
                ObjectRole::Emblem { controller } => Some(*controller),
                ObjectRole::ZoneCard => None,
            },
        }
    }

    pub(in crate::game) fn untap_step_restricted(
        &self,
        object: ObjectId,
        checked: bool,
    ) -> Result<bool, EngineFault> {
        self.object(object).ok_or(EngineFault::Characteristics)?;
        crate::state::untap_step_restricted(
            self.state,
            object,
            self.controller(object)
                .ok_or(EngineFault::Characteristics)?,
            checked,
        )
        .map_err(|_| EngineFault::Proposal)
    }
}

fn lethal_threshold(
    uses_power: bool,
    power: Option<vizier_core::CheckedI64>,
    toughness: Option<vizier_core::CheckedI64>,
) -> Option<vizier_core::CheckedI64> {
    if uses_power { power } else { toughness }
}

#[cfg(test)]
mod lethal_threshold_tests {
    use super::lethal_threshold;
    use vizier_core::CheckedI64;

    #[test]
    fn selected_characteristic_is_not_clamped_or_fabricated() {
        let power = Some(CheckedI64::new(-1));
        let toughness = Some(CheckedI64::new(4));
        assert_eq!(lethal_threshold(true, power, toughness), power);
        assert_eq!(lethal_threshold(false, power, toughness), toughness);
        assert_eq!(lethal_threshold(true, None, toughness), None);
    }
}
