impl MagicEngine {
    pub(super) fn mana_spend_kind(&self, object: ObjectId) -> super::mana::ManaSpendKind {
        if super::bestow::selected(self, object) {
            return super::mana::ManaSpendKind::SpellWithObject(
                self.pack
                    .catalog()
                    .registries
                    .card_types
                    .id_for("Enchantment")
                    .into_iter()
                    .collect(),
                object,
            );
        }
        let type_line = if self.chose_adventure_face(object) {
            self.card_definition(object)
                .and_then(|id| super::adventure_layout::spell_face(&self.pack, id))
                .and_then(|face| self.pack.catalog().face(face))
                .map(|face| face.type_line.clone())
        } else {
            self.characteristic_query()
                .derive_shared(object)
                .ok()
                .map(|current| current.type_line.clone())
        };
        super::equipment_mana::spell_kind(self.pack.catalog(), object, type_line.as_ref())
    }

    pub(super) fn mana_spend_kind_for_activation_source(
        &self,
        source: ObjectId,
    ) -> super::mana::ManaSpendKind {
        super::mana::ManaSpendKind::ActivatedAbility(self.mana_activation_permanent_types(source))
    }

    pub(super) fn mana_activation_permanent_types(
        &self,
        source: ObjectId,
    ) -> Vec<vizier_content_magic::CardTypeId> {
        if self.source_ability_zone(source) != Some(crate::state::ZoneKind::Battlefield) {
            return Vec::new();
        }
        self.characteristic_query()
            .derive_shared(source)
            .map(|current| current.type_line.card_types.to_vec())
            .unwrap_or_default()
    }

    pub(super) fn mana_spend_kind_for_subject(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> super::mana::ManaSpendKind {
        match subject {
            super::in_flight::InFlightSubject::Cast(object) => self.mana_spend_kind(object),
            super::in_flight::InFlightSubject::CastBack(object) => {
                let type_line = self
                    .card_definition(object)
                    .and_then(|definition| self.pack.cast_back_face(definition))
                    .and_then(|face| self.pack.catalog().face(face))
                    .map(|face| &face.type_line);
                super::equipment_mana::spell_kind(self.pack.catalog(), object, type_line)
            }
            super::in_flight::InFlightSubject::ActivatedAbility(activation) => {
                if super::morph::is_cast_subject(self, activation) {
                    super::morph::cast_spend_kind(self, activation.source)
                } else if super::morph::turn_up_keyword(self, activation).is_some() {
                    super::mana::ManaSpendKind::Other
                } else {
                    super::equipment_mana::activation_kind(self, activation)
                }
            }
            super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                let cumulative_upkeep = self
                    .rules_query()
                    .resolution_ability(object)
                    .and_then(|ability| self.pack.catalog().ability(ability.definition))
                    .and_then(|ability| ability.resolution_payment.as_ref())
                    .is_some_and(|payment| {
                        matches!(
                            payment.cost,
                            vizier_content_magic::ResolutionPaymentCost::PerSourceCounter {
                                counter: vizier_content_magic::CounterKind::Age,
                                ..
                            } | vizier_content_magic::ResolutionPaymentCost::PerSourceCounterAndLife {
                                counter: vizier_content_magic::CounterKind::Age,
                                ..
                            }
                        )
                    });
                if cumulative_upkeep {
                    super::mana::ManaSpendKind::CumulativeUpkeep
                } else {
                    super::mana::ManaSpendKind::Other
                }
            }
            super::in_flight::InFlightSubject::ResolutionSpell(_)
            | super::in_flight::InFlightSubject::SpecialAction(_)
            | super::in_flight::InFlightSubject::PlayLand(_)
            | super::in_flight::InFlightSubject::TurnUntap(_)
            | super::in_flight::InFlightSubject::TriggerPlacement(_)
            | super::in_flight::InFlightSubject::TurnBoundary
            | super::in_flight::InFlightSubject::OpeningHand
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration => super::mana::ManaSpendKind::Other,
        }
    }
}
