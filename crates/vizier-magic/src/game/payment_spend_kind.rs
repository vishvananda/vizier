use vizier_content_magic::ManaSpendSubjectFact as Fact;

impl MagicEngine {
    pub(super) fn mana_spend_kind(&self, object: ObjectId) -> super::mana::ManaSpendKind {
        if super::bestow::selected(self, object) {
            // Bestow changes the types as the spell is cast, not the colors
            // (702.103b).
            let mut traits = self.current_spend_traits(object);
            traits.card_types = self
                .pack
                .permanent_type_id(vizier_content_magic::PermanentType::Enchantment)
                .into_iter()
                .collect();
            traits.subtypes = self
                .pack
                .aura_subtype()
                .into_iter()
                .collect::<Vec<_>>()
                .into();
            self.set_cast_facts(&mut traits, object, self.selected_spell_face(object));
            return super::mana::ManaSpendKind::SpellWithObject(traits, object);
        }
        let (face, traits) = if self.chose_adventure_face(object) {
            let face = self
                .card_definition(object)
                .and_then(|id| super::adventure_layout::spell_face(&self.pack, id));
            (face, self.face_spend_traits(face))
        } else {
            (
                self.selected_spell_face(object),
                self.current_spend_traits(object),
            )
        };
        let traits = self.with_spell_facts(traits, object, face);
        super::equipment_mana::spell_kind(self.pack.catalog(), object, traits)
    }

    /// Adds what only a spell has. `face` is the face being cast.
    fn with_spell_facts(
        &self,
        mut traits: super::mana::SpendTraits,
        object: ObjectId,
        face: Option<vizier_content_magic::FaceDefId>,
    ) -> super::mana::SpendTraits {
        let face = face.and_then(|id| self.pack.catalog().face(id));
        // The election of kicker comes before the payment (rule 601.2b). As
        // the spell is offered it can still be elected.
        let kickable = face.is_some_and(|face| face.kicker_cost.is_some());
        let mut kicked = None;
        let empty = std::collections::BTreeMap::new();
        let variables = self
            .in_flight
            .as_ref()
            .filter(|pending| {
                pending.subject == super::in_flight::InFlightSubject::Cast(object)
                    || pending.subject == super::in_flight::InFlightSubject::CastBack(object)
            })
            .and_then(|pending| {
                if let super::in_flight::InFlightStage::Payment(choices) = &pending.stage {
                    kicked = Some(choices.times_kicked > 0);
                    Some(&choices.variables)
                } else {
                    None
                }
            })
            .unwrap_or(&empty);
        let variable_cost = face.is_some_and(|face| self.pack.face_has_variable_mana_cost(face.id));
        traits.spell = super::mana::SpellFacts {
            mana_value: face
                .and_then(|face| self.pack.mana_value(face.id, variables))
                .map(crate::state::GameInt::get),
            variable_cost,
            x_open: variable_cost && !variables.contains_key(&crate::state::VariableId(0)),
            without_abilities: face
                .is_some_and(|face| face.abilities.is_empty() && face.keywords.is_empty())
                && traits.current_without_abilities(),
            commander: self.is_payers_commander(object),
            paid_only_with: face.and_then(|face| self.spell_mana_source(face)),
        };
        self.set_cast_facts(&mut traits, object, face.map(|face| face.id));
        traits.subject.set(Fact::CostHasX, variable_cost);
        traits.subject.set(Fact::Kicked, kicked.unwrap_or(kickable));
        traits
    }

    /// The rule of the printed face about the mana that pays it. It functions
    /// wherever the spell is cast from (rules 113.6e and 601.2h). Linear in
    /// the abilities of the face.
    fn spell_mana_source(
        &self,
        face: &vizier_content_magic::FaceDefinition,
    ) -> Option<vizier_content_magic::SpellManaSource> {
        if !self.pack.marks_mana_producers() {
            return None;
        }
        face.abilities
            .iter()
            .filter_map(|id| self.pack.catalog().ability(*id))
            .flat_map(|ability| self.pack.ability_static_restrictions(ability))
            .find_map(|(_, restriction)| {
                if let vizier_content_magic::StaticRestriction::SpellPaidOnlyWith(source) =
                    restriction
                {
                    Some(*source)
                } else {
                    None
                }
            })
    }

    /// The spend kind of a cast whose elections are made. The finisher takes
    /// the payment in flight before it pays, so the facts that an election
    /// decides are read from the choices (rules 601.2b and 601.2h).
    pub(super) fn mana_spend_kind_as_elected(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> super::mana::ManaSpendKind {
        use super::mana::ManaSpendKind as Kind;
        let mut kind = self.mana_spend_kind_for_subject(subject);
        let super::in_flight::InFlightSubject::Cast(object) = subject else {
            return kind;
        };
        if let Kind::Spell(traits)
        | Kind::SpellWithObject(traits, _)
        | Kind::EquipmentSpellWithObject(traits, _) = &mut kind
        {
            let face = self.selected_spell_face(object);
            traits.spell.x_open = false;
            traits.spell.mana_value = face
                .and_then(|face| self.pack.mana_value(face, &choices.variables))
                .map(crate::state::GameInt::get)
                .or(traits.spell.mana_value);
            traits.subject.set(Fact::Kicked, choices.times_kicked > 0);
        }
        kind
    }

    /// What predicate terms read of a cast: where the spell comes from and the
    /// keywords of the face cast, one that was granted included.
    pub(super) fn set_cast_facts(
        &self,
        traits: &mut super::mana::SpendTraits,
        object: ObjectId,
        face: Option<vizier_content_magic::FaceDefId>,
    ) {
        use crate::state::{ObjectRole, RegionScope, ZoneKind};
        let catalog = self.pack.catalog();
        let face = face.and_then(|id| catalog.face(id));
        // A face states a keyword cost by the cost itself, and a keyword
        // without one by its name.
        let [devoid, flashback, freerunning] = self.pack.spend_keywords();
        let printed_devoid =
            devoid.is_some_and(|keyword| face.is_some_and(|face| face.keywords.contains(&keyword)));
        for (fact, keyword, printed) in [
            (Fact::Devoid, devoid, printed_devoid),
            (
                Fact::Flashback,
                flashback,
                face.is_some_and(|face| self.pack.face_prints_flashback(face)),
            ),
            (
                Fact::Freerunning,
                freerunning,
                face.is_some_and(|face| face.freerunning_cost.is_some())
                    || super::combat_cost_grant::has_freerunning(
                        self,
                        object,
                        face.map(|face| face.id),
                    ),
            ),
        ] {
            let granted = keyword.is_some_and(|keyword| traits.current_has_keyword(keyword));
            traits.subject.set(fact, printed || granted);
        }
        traits.subject.set(Fact::FaceDown, false);
        traits.subject.set(Fact::Disturb, false);
        let Some(state) = self.state.objects().get(object) else {
            return;
        };
        // As costs are paid, the card can still be in the zone it is cast from.
        let origin = if let ObjectRole::Spell(spell) = &state.role {
            spell.cast_from
        } else {
            state.location
        };
        let origin_region = self.state.active_instance().regions.get(origin.region);
        traits.subject.set(
            Fact::CastFromExile,
            origin_region
                .is_some_and(|r| r.kind == ZoneKind::Exile && r.scope == RegionScope::Shared),
        );
        let Some(owner) = self.owner(object) else {
            return;
        };
        traits.subject.set(
            Fact::CastFromGraveyard,
            origin_region.is_some_and(|r| {
                r.kind == ZoneKind::Graveyard && r.scope == RegionScope::Player(owner)
            }),
        );
        let Some(payer) = self.spend_payer(object) else {
            return;
        };
        traits.subject.set(Fact::Owned, owner == payer);
        traits.subject.set(
            Fact::CastFromHand,
            origin_region
                .is_some_and(|r| r.kind == ZoneKind::Hand && r.scope == RegionScope::Player(payer)),
        );
    }

    /// The player who pays the costs of this spell.
    fn spend_payer(&self, object: ObjectId) -> Option<vizier_core::PlayerId> {
        self.in_flight
            .as_ref()
            .filter(|pending| pending.subject.object_opt() == Some(object))
            .map(|pending| pending.decision_player)
            .or_else(|| self.priority_holder())
    }

    /// Whether the cost that the resolving ability asks for contains {X}: an
    /// amount that the payer chooses, a printed {X}, or the X that was
    /// announced (rule 107.3). A computed amount of another kind does not say
    /// how it is printed.
    fn resolution_cost_has_x(&self, object: ObjectId) -> bool {
        use vizier_content_magic::{
            ResolutionNumberExpression as Number, ResolutionPaymentCost as Cost,
        };
        self.rules_query()
            .resolution_ability(object)
            .and_then(|ability| self.pack.catalog().ability(ability.definition))
            .and_then(|ability| ability.resolution_payment.as_ref())
            .is_some_and(|payment| match &payment.cost {
                Cost::AnyAmount => true,
                Cost::Fixed(cost) | Cost::FixedReflexive { cost, .. } => {
                    self.pack.cost_contains_x(*cost)
                }
                Cost::DynamicGeneric(amount) => matches!(
                    amount,
                    Number::AnnouncedSpellX
                        | Number::ResolutionVariable { .. }
                        | Number::ActivationVariable { .. }
                ),
                _ => false,
            })
    }

    /// The permanent that a turn-face-up cost is paid for (CR 702.37e,
    /// 701.34e).
    pub(super) fn turn_face_up_spend_kind(
        &self,
        object: ObjectId,
        morph_cost: bool,
    ) -> super::mana::ManaSpendKind {
        let mut traits = self.mana_activation_source_traits(object);
        let manifested = self
            .state
            .objects()
            .get(object)
            .and_then(|state| state.representation.card_like())
            .and_then(|card| card.face.face_down)
            == Some(super::manifest::MANIFEST_FACE_DOWN);
        traits.subject.set(Fact::Manifested, manifested);
        traits.subject.set(Fact::MorphCost, morph_cost);
        super::mana::ManaSpendKind::TurnFaceUp(traits)
    }

    /// "Your commander": the player who would pay designated it (903.3).
    pub(super) fn is_payers_commander(&self, object: ObjectId) -> bool {
        let Some(state) = self.state.objects().get(object) else {
            return false;
        };
        let payer = self.spend_payer(object);
        crate::state::commander::components(&self.state, state)
            .any(|(_, player)| Some(player) == payer)
    }

    /// The characteristics as costs are paid (601.2h).
    fn current_spend_traits(&self, object: ObjectId) -> super::mana::SpendTraits {
        self.characteristic_query()
            .derive_shared(object)
            .map_or_else(
                |_| super::mana::SpendTraits::unknown(),
                super::mana::SpendTraits::current,
            )
    }

    /// A face chosen for casting which the object does not yet show.
    fn face_spend_traits(
        &self,
        face: Option<vizier_content_magic::FaceDefId>,
    ) -> super::mana::SpendTraits {
        let catalog = self.pack.catalog();
        face.and_then(|id| catalog.face(id))
            .and_then(|face| {
                let colors = crate::state::printed_face_colors(catalog, face.id).ok()?;
                let mut type_line = face.type_line.clone();
                if !face.keywords.is_empty() {
                    vizier_content_magic::apply_changeling(catalog, &mut type_line, &face.keywords);
                }
                vizier_content_magic::apply_defined_subtypes(
                    catalog,
                    &face.abilities,
                    &mut type_line,
                );
                Some(super::mana::SpendTraits::of(type_line, colors))
            })
            .unwrap_or_else(super::mana::SpendTraits::unknown)
    }

    pub(super) fn mana_spend_kind_for_activation_source(
        &self,
        source: ObjectId,
    ) -> super::mana::ManaSpendKind {
        super::mana::ManaSpendKind::ActivatedAbility(self.mana_activation_source_traits(source))
    }

    /// A source in any zone; only one on the battlefield is a permanent.
    pub(super) fn mana_activation_source_traits(
        &self,
        source: ObjectId,
    ) -> super::mana::SpendTraits {
        let mut traits = self.current_spend_traits(source);
        traits.permanent =
            self.source_ability_zone(source) == Some(crate::state::ZoneKind::Battlefield);
        traits
    }

    pub(super) fn mana_spend_kind_for_subject(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> super::mana::ManaSpendKind {
        match subject {
            super::in_flight::InFlightSubject::Cast(object) => self.mana_spend_kind(object),
            super::in_flight::InFlightSubject::CastBack(object) => {
                let definition = self.card_definition(object);
                let face = definition.and_then(|id| self.pack.cast_back_face(id));
                let mut traits = self.with_spell_facts(self.face_spend_traits(face), object, face);
                // A transforming card keeps the mana value of its front face
                // (202.3b).
                if let Some(front) = definition
                    .and_then(|id| self.pack.catalog().card(id))
                    .filter(|card| card.layout == vizier_content_magic::Layout::Transform)
                    .map(|card| card.default_face)
                {
                    traits.spell.mana_value = self
                        .pack
                        .mana_value(front, &std::collections::BTreeMap::new())
                        .map(crate::state::GameInt::get);
                }
                // The back face of this subject can be a disturb cast (702.146a).
                let disturb = self
                    .spend_payer(object)
                    .is_some_and(|payer| super::disturb::can_cast(self, object, payer));
                traits.subject.set(Fact::Disturb, disturb);
                super::equipment_mana::spell_kind(self.pack.catalog(), object, traits)
            }
            super::in_flight::InFlightSubject::ActivatedAbility(activation) => {
                if super::morph::is_cast_subject(self, activation) {
                    super::morph::cast_spend_kind(self, activation.source)
                } else if let Some(tag) = super::morph::turn_up_keyword(self, activation) {
                    self.turn_face_up_spend_kind(
                        activation.source,
                        tag == super::morph::MORPH_FACE_DOWN,
                    )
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
                } else if self.resolution_cost_has_x(object) {
                    super::mana::ManaSpendKind::OtherWithX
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
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::CombatDeclaration => super::mana::ManaSpendKind::Other,
        }
    }
}
