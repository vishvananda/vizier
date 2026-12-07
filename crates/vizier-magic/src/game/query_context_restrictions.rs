use super::RulesQuery;
use crate::game::query::TargetingContext;
use crate::game::{EngineFault, protection, targeting_restriction};
use crate::state::{ObjectReference, ObjectRole};
use vizier_core::ObjectId;

impl RulesQuery<'_> {
    pub(in crate::game) fn memoized_activation_trigger_sources(
        &self,
        scan: impl FnOnce() -> bool,
    ) -> bool {
        crate::game::payment_memo::activation_trigger_sources(self.state, self.address(), scan)
    }

    /// The active flow shares the existing revision-fenced restriction memo
    /// with payment. A query for a different flow derives its own live rules.
    pub(in crate::game) fn has_live_static_restriction(
        &self,
        restriction: &vizier_content_magic::StaticRestriction,
    ) -> Result<bool, EngineFault> {
        use crate::game::payment_memo;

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
        if is_active {
            payment_memo::remember_live_static_restrictions(self.state, &live);
        }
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
            ),
            aura,
            &enchant.predicate,
            crate::state::RelationEndpoint::Object(target),
            false,
        )
        .is_ok_and(|legal| legal)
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

    pub(in crate::game) fn allows_targeting(
        &self,
        target: ObjectId,
        source: &ObjectReference,
        context: TargetingContext,
    ) -> bool {
        if self.object(target).is_none() || self.reference_object(source).is_none() {
            return false;
        }
        if self.prevents_keyword_targeting(target, source, context) {
            return false;
        }
        context
            .source_colors
            .map_or_else(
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
                        protection::reference_protection_types(
                            self.state,
                            self.pack,
                            self.characteristic_rules,
                            source,
                        )?,
                    )
                },
            )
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
            })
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
            && self
                .object(target)
                .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
        {
            return true;
        }
        let opposing = context
            .source_controller
            .or_else(|| self.source_controller_for_targeting(source))
            .zip(self.controller(target))
            .is_some_and(|(source, target)| self.players_are_opponents(source, target));
        opposing
            && (keywords
                .id_for("Hexproof")
                .is_some_and(|id| current.keywords.contains(&id))
                || self.qualified_hexproof_prevents_targeting(
                    &current.keywords,
                    source,
                    context.source_colors,
                ))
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
