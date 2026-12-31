use vizier_content_magic::{
    ColorSet, GrantedKeyword, PermanentType, StaticDamageSource, StaticRestriction,
};

use super::EngineFault;
use crate::game::query::RulesQuery;
use crate::state::{
    BlockStatus, ChosenSourceFilter, CurrentCharacteristics, ObjectReference, ObjectRole,
    Representation,
};

impl RulesQuery<'_> {
    pub(super) fn chosen_source_filter_matches(
        &self,
        source: &ObjectReference,
        operands: &[crate::state::TypedValue],
    ) -> Result<bool, EngineFault> {
        use crate::state::TypedValue;
        if operands.is_empty() {
            return Ok(true);
        }
        let [TypedValue::Integer(kind), TypedValue::Integer(mask)] = operands else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let filter = ChosenSourceFilter::from_operands(kind.get(), mask.get())
            .ok_or(EngineFault::ProgramEvaluation)?;
        self.source_has_prevention_quality(source, filter)
    }

    pub(in crate::game) fn source_has_prevention_quality(
        &self,
        source: &ObjectReference,
        filter: ChosenSourceFilter,
    ) -> Result<bool, EngineFault> {
        match filter {
            ChosenSourceFilter::Any => Ok(true),
            ChosenSourceFilter::Color(mask) => {
                Ok(self.damage_source_colors(source)?.bits() & mask != 0)
            }
            ChosenSourceFilter::PermanentTypes(mask) => {
                let current = self.damage_source_characteristics(source)?;
                Ok(PermanentType::ALL.into_iter().any(|kind| {
                    mask & kind.runtime_bit() != 0
                        && self
                            .pack
                            .permanent_type_id(kind)
                            .is_some_and(|id| current.type_line.card_types.contains(&id))
                }))
            }
        }
    }

    /// Effective colors for prevention and protection against damage.
    pub(in crate::game) fn damage_source_colors(
        &self,
        source: &ObjectReference,
    ) -> Result<ColorSet, EngineFault> {
        let (source, role) = self.damage_source_reference(source)?;
        // An emblem that deals damage has no colors (rule 114.3).
        if matches!(role, ObjectRole::Emblem { .. }) {
            return Ok(ColorSet::default());
        }
        let colors = match source {
            ObjectReference::Live(id) => {
                self.current_characteristics_shared(id)
                    .map_err(|_| EngineFault::Characteristics)?
                    .colors
            }
            ObjectReference::LastKnown(id) => {
                self.last_known(id)
                    .ok_or(EngineFault::Characteristics)?
                    .characteristics
                    .colors
            }
        };
        if colors != ColorSet::default()
            && matches!(role, ObjectRole::Permanent(_) | ObjectRole::Spell(_))
            && self.live_static_restrictions()?.iter().any(|rule| {
                matches!(rule.restriction, StaticRestriction::DamageSourceColorOverride { colors: ref overridden }
                    if overridden.iter().any(|color| colors.contains(*color)))
            })
        {
            return Ok(ColorSet::default());
        }
        Ok(colors)
    }

    pub(super) fn damage_source_is_flying_creature(
        &self,
        source: &ObjectReference,
    ) -> Result<bool, EngineFault> {
        let current = self.damage_source_characteristics(source)?;
        let creature = self
            .pack
            .catalog()
            .registries
            .card_types
            .id_for(PermanentType::Creature.oracle_name());
        let flying = self
            .pack
            .catalog()
            .registries
            .keywords
            .id_for(GrantedKeyword::Flying.oracle_name());
        Ok(
            creature.is_some_and(|id| current.type_line.card_types.contains(&id))
                && flying.is_some_and(|id| current.keywords.contains(&id)),
        )
    }

    pub(super) fn damage_source_is_attacking_creature_without_flying(
        &self,
        source: &ObjectReference,
    ) -> Result<bool, EngineFault> {
        let (_, Some(object)) = self.damage_origin(source)? else {
            return Ok(false);
        };
        let current = self.damage_source_characteristics(source)?;
        let creature = self
            .pack
            .catalog()
            .registries
            .card_types
            .id_for(PermanentType::Creature.oracle_name());
        let flying = self
            .pack
            .catalog()
            .registries
            .keywords
            .id_for(GrantedKeyword::Flying.oracle_name());
        Ok(
            creature.is_some_and(|id| current.type_line.card_types.contains(&id))
                && !flying.is_some_and(|id| current.keywords.contains(&id))
                && self.active_flow().combat.as_ref().is_some_and(|combat| {
                    combat
                        .attackers
                        .iter()
                        .any(|attacker| attacker.attacker == object)
                }),
        )
    }

    pub(in crate::game) fn static_damage_source_matches(
        &self,
        source: &ObjectReference,
        expected: &StaticDamageSource,
        restriction_source: vizier_core::ObjectId,
    ) -> Result<bool, EngineFault> {
        if self.reference_object(source).is_none() {
            return Err(EngineFault::Characteristics);
        }
        match expected {
            StaticDamageSource::Any => Ok(true),
            StaticDamageSource::ChosenColor | StaticDamageSource::LastChosenColor => {
                let Some(chosen) = self.chosen_color(restriction_source) else {
                    return Ok(false);
                };
                Ok(self.damage_source_colors(source)?.contains(chosen))
            }
            StaticDamageSource::AttachedObject => Ok(self
                .attached_object(restriction_source)
                .is_some_and(|attached| *source == ObjectReference::Live(attached))),
            StaticDamageSource::PermanentTypes(permanent_types)
            | StaticDamageSource::BattlefieldTypes(permanent_types) => {
                let current = self.damage_source_characteristics(source)?;
                let requires_permanent =
                    matches!(expected, StaticDamageSource::BattlefieldTypes(_));
                Ok((!requires_permanent
                    || matches!(self.damage_origin(source)?.0, ObjectRole::Permanent(_)))
                    && permanent_types.iter().all(|permanent_type| {
                        self.pack
                            .catalog()
                            .registries
                            .card_types
                            .id_for(permanent_type.oracle_name())
                            .is_some_and(|card_type| {
                                current.type_line.card_types.contains(&card_type)
                            })
                    }))
            }
            StaticDamageSource::CardTypes(card_types) => {
                let current = self.damage_source_characteristics(source)?;
                Ok(
                    matches!(self.damage_origin(source)?.0, ObjectRole::Spell(_))
                        && card_types.iter().any(|card_type| {
                            self.pack
                                .catalog()
                                .registries
                                .card_types
                                .id_for(card_type.oracle_name())
                                .is_some_and(|card_type| {
                                    current.type_line.card_types.contains(&card_type)
                                })
                        }),
                )
            }
            StaticDamageSource::ChosenColorSpells(card_types) => {
                let spells = StaticDamageSource::CardTypes(card_types.clone());
                Ok(
                    self.static_damage_source_matches(source, &spells, restriction_source)?
                        && self.static_damage_source_matches(
                            source,
                            &StaticDamageSource::ChosenColor,
                            restriction_source,
                        )?,
                )
            }
            StaticDamageSource::Subtype(subtype)
            | StaticDamageSource::BattlefieldSubtype(subtype) => {
                let current = self.damage_source_characteristics(source)?;
                let requires_permanent =
                    matches!(expected, StaticDamageSource::BattlefieldSubtype(_));
                Ok((!requires_permanent
                    || matches!(self.damage_origin(source)?.0, ObjectRole::Permanent(_)))
                    && self
                        .pack
                        .catalog()
                        .registries
                        .subtypes
                        .id_for(subtype)
                        .is_some_and(|subtype| current.type_line.subtypes.contains(&subtype)))
            }
            StaticDamageSource::UnblockedCreature => {
                let current = self.damage_source_characteristics(source)?;
                let (ObjectRole::Permanent(_), Some(object)) = self.damage_origin(source)? else {
                    return Ok(false);
                };
                let is_creature = self
                    .pack
                    .catalog()
                    .registries
                    .card_types
                    .id_for("Creature")
                    .is_some_and(|kind| current.type_line.card_types.contains(&kind));
                Ok(is_creature
                    && self.active_flow().combat.as_ref().is_some_and(|combat| {
                        combat.attackers.iter().any(|attacker| {
                            attacker.attacker == object
                                && attacker.block_status == BlockStatus::Unblocked
                        })
                    }))
            }
        }
    }

    pub(in crate::game) fn damage_source_reference(
        &self,
        source: &ObjectReference,
    ) -> Result<(ObjectReference, &ObjectRole), EngineFault> {
        let mut source = source;
        for _ in 0..8 {
            let object = self
                .reference_object(source)
                .ok_or(EngineFault::Characteristics)?;
            match &object.representation {
                Representation::Ability { source: origin, .. } => source = origin,
                _ => return Ok((source.clone(), &object.role)),
            }
        }
        Err(EngineFault::Characteristics)
    }

    fn damage_origin(
        &self,
        source: &ObjectReference,
    ) -> Result<(&ObjectRole, Option<vizier_core::ObjectId>), EngineFault> {
        let (source, role) = self.damage_source_reference(source)?;
        let live = match source {
            ObjectReference::Live(id) => Some(id),
            ObjectReference::LastKnown(_) => None,
        };
        Ok((role, live))
    }

    pub(in crate::game) fn damage_source_characteristics(
        &self,
        source: &ObjectReference,
    ) -> Result<CurrentCharacteristics, EngineFault> {
        let (source, role) = self.damage_source_reference(source)?;
        if matches!(role, ObjectRole::Emblem { .. }) {
            let ObjectReference::Live(id) = source else {
                return Err(EngineFault::Characteristics);
            };
            return self
                .object(id)
                .and_then(|object| {
                    crate::state::emblem::retained_metadata(self.pack.catalog(), object)
                })
                .ok_or(EngineFault::Characteristics);
        }
        match source {
            ObjectReference::Live(id) => self
                .current_characteristics(id)
                .map_err(|_| EngineFault::Characteristics),
            ObjectReference::LastKnown(id) => self
                .last_known(id)
                .map(|known| (*known.characteristics).clone())
                .ok_or(EngineFault::Characteristics),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::game::test_support;
    use crate::state::{ChosenSourceFilter, ObjectRole, TypedValue, ZoneKind};
    use vizier_core::{CheckedI64, MatchId, PlayerId};

    fn captures(filter: ChosenSourceFilter) -> [TypedValue; 2] {
        let (kind, mask) = filter.operands();
        [
            TypedValue::Integer(CheckedI64::new(kind)),
            TypedValue::Integer(CheckedI64::new(mask)),
        ]
    }

    pub(in crate::game) fn filtered_prevention_checks_current_and_last_known_source_properties() {
        super::super::attached_redirection::tests::redirects_only_one_point_from_damage_to_the_attached_object();
        super::super::target_chosen_source::tests::chosen_source_prevention_only_covers_the_locked_object_recipient();
        crate::state::assert_targeted_damage_interception();
        let (mut engine, _, _, source, _) = test_support::setup_two_bears(MatchId([63; 16]));
        let reference = ObjectReference::Live(source);
        let green = captures(ChosenSourceFilter::Color(
            vizier_content_magic::ManaColor::Green.runtime_bit(),
        ));
        let red = captures(ChosenSourceFilter::Color(
            vizier_content_magic::ManaColor::Red.runtime_bit(),
        ));
        let creature = captures(ChosenSourceFilter::PermanentTypes(
            PermanentType::Creature.runtime_bit(),
        ));
        let artifact = captures(ChosenSourceFilter::PermanentTypes(
            PermanentType::Artifact.runtime_bit(),
        ));
        for (operands, expected) in [
            (green.clone(), true),
            (red.clone(), false),
            (creature.clone(), true),
            (artifact.clone(), false),
        ] {
            assert_eq!(
                engine
                    .rules_query()
                    .chosen_source_filter_matches(&reference, &operands),
                Ok(expected)
            );
        }
        test_support::move_to_zone(
            &mut engine,
            source,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            900,
        );
        let known = engine
            .state
            .last_known
            .latest_for(source)
            .expect("departed incarnation");
        let reference = ObjectReference::LastKnown(known);
        for (operands, expected) in [
            (green, true),
            (red, false),
            (creature, true),
            (artifact, false),
        ] {
            assert_eq!(
                engine
                    .rules_query()
                    .chosen_source_filter_matches(&reference, &operands),
                Ok(expected)
            );
        }
    }

    pub(in crate::game) fn filtered_prevention_rejects_invalid_operand_tags_and_masks() {
        use vizier_rules::ChosenSourceFilterKind as Kind;
        for (kind, mask) in [
            (99, 1),
            (Kind::Color.runtime_tag(), 32),
            (Kind::PermanentType.runtime_tag(), 0),
            (Kind::Any.runtime_tag(), 1),
        ] {
            assert_eq!(ChosenSourceFilter::from_operands(kind, mask), None);
        }
        // A permanent without a chosen color offers no source.
        let none = ChosenSourceFilter::from_operands(Kind::Color.runtime_tag(), 0);
        assert_eq!(none, Some(ChosenSourceFilter::Color(0)));
        let multiple = ChosenSourceFilter::Color(
            vizier_content_magic::ManaColor::Black.runtime_bit()
                | vizier_content_magic::ManaColor::Red.runtime_bit(),
        );
        let (kind, mask) = multiple.operands();
        assert_eq!(
            ChosenSourceFilter::from_operands(kind, mask),
            Some(multiple)
        );
    }
}
