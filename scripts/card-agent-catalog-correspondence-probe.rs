// Append only in the pinned, disposable characterization probe module.
// Debug is retained as complete residual evidence, never parsed to find IDs.
// All identity extraction below operates on the actual typed catalog fields.
mod catalog_correspondence {
    use vizier_content_magic::*;

    #[derive(Default)]
    struct References(Vec<serde_json::Value>);

    impl References {
        fn id<K>(&mut self, id: &mut vizier_core::DenseId<K>, domain: &str) {
            self.0.push(serde_json::json!([domain, id.index()]));
            *id = vizier_core::DenseId::from_index(0);
        }

        fn ids<K>(&mut self, ids: &mut [vizier_core::DenseId<K>], domain: &str) {
            for id in ids {
                self.id(id, domain);
            }
        }

        fn optional<K>(&mut self, id: &mut Option<vizier_core::DenseId<K>>, domain: &str) {
            if let Some(id) = id {
                self.id(id, domain);
            }
        }

        fn types(&mut self, value: &mut TypeLine) {
            self.ids(&mut value.supertypes, "SupertypeId");
            self.ids(&mut value.card_types, "CardTypeId");
            self.ids(&mut value.subtypes, "SubtypeId");
        }

        fn owner(&mut self, value: &mut AbilityOwner) {
            match value {
                AbilityOwner::Face(id) => self.id(id, "FaceDefinitionId"),
                AbilityOwner::Token(id) => self.id(id, "TokenDefinitionId"),
            }
        }

        fn target(&mut self, value: &mut TargetPredicate) {
            match value {
                TargetPredicate::PermanentTypes(ids)
                | TargetPredicate::SpellTypes(ids)
                | TargetPredicate::SourceControllerPermanentTypes(ids) => {
                    self.ids(ids, "CardTypeId")
                }
                TargetPredicate::SpellCharacteristics {
                    required_types,
                    exclude_if_targeted_by_other_same_name_source_type,
                    ..
                } => {
                    self.ids(required_types, "CardTypeId");
                    self.optional(
                        exclude_if_targeted_by_other_same_name_source_type,
                        "CardTypeId",
                    );
                }
                TargetPredicate::PermanentSubtypes(ids)
                | TargetPredicate::PermanentWithoutSubtypes(ids)
                | TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(ids) => {
                    self.ids(ids, "SubtypeId")
                }
                TargetPredicate::PermanentCharacteristics {
                    required_types,
                    required_subtypes,
                    required_keywords,
                    excluded_types,
                    excluded_subtypes,
                    ..
                } => {
                    self.ids(required_types, "CardTypeId");
                    self.ids(required_subtypes, "SubtypeId");
                    self.ids(required_keywords, "KeywordAbilityId");
                    self.ids(excluded_types, "CardTypeId");
                    self.ids(excluded_subtypes, "SubtypeId");
                }
                TargetPredicate::PermanentAttachedToTypes {
                    required_subtypes,
                    attached_to_types,
                } => {
                    self.ids(required_subtypes, "SubtypeId");
                    self.ids(attached_to_types, "CardTypeId");
                }
                TargetPredicate::ObjectNumericComparison(value) => {
                    self.ids(&mut value.required_types, "CardTypeId")
                }
                TargetPredicate::SourceControllerZoneCards { card_types, .. }
                | TargetPredicate::ZoneCards { card_types, .. }
                | TargetPredicate::TargetPlayerZoneCards { card_types, .. } => {
                    self.ids(card_types, "CardTypeId")
                }
                // These variants contain no catalog ID. The record guard below
                // rejects any future DenseId not explicitly visited here.
                _ => {}
            }
        }

        fn targets(&mut self, values: &mut [TargetGroupDefinition]) {
            for value in values {
                self.target(&mut value.predicate);
            }
        }

        fn condition(&mut self, value: &mut Option<PermanentSetCondition>) {
            if let Some(value) = value {
                self.ids(&mut value.predicate.card_types, "CardTypeId");
                self.ids(&mut value.predicate.required_subtypes, "SubtypeId");
                self.ids(&mut value.predicate.excluded_subtypes, "SubtypeId");
            }
        }

        fn restrictions(&mut self, values: &mut [ManaSpendRestrictionDefinition]) {
            for value in values {
                match value {
                    ManaSpendRestrictionDefinition::NotForGenericCosts => {}
                    ManaSpendRestrictionDefinition::Term(term) => {
                        if let ManaSpendAtom::Quality(quality) = &mut term.atom {
                            self.spend_quality(quality);
                        }
                    }
                    ManaSpendRestrictionDefinition::Rider(rider) => {
                        if let Some(spell) = &mut rider.spell {
                            self.spend_quality(&mut spell.quality);
                            self.optional(&mut spell.card_type, "CardTypeId");
                        }
                    }
                }
            }
        }

        fn spend_quality(&mut self, value: &mut ManaSpendQuality) {
            match value {
                ManaSpendQuality::CardType(id) => self.id(id, "CardTypeId"),
                ManaSpendQuality::Subtype(id) => self.id(id, "SubtypeId"),
                ManaSpendQuality::Supertype(id) => self.id(id, "SupertypeId"),
                ManaSpendQuality::Any
                | ManaSpendQuality::Color(_)
                | ManaSpendQuality::Colorless
                | ManaSpendQuality::Multicolored
                | ManaSpendQuality::Fact(_) => {}
            }
        }

        fn payment(&mut self, value: &mut ResolutionPaymentDefinition) {
            match &mut value.cost {
                ResolutionPaymentCost::Fixed(id)
                | ResolutionPaymentCost::PerSourceCounter { cost: id, .. } => {
                    self.id(id, "CostExpressionId")
                }
                ResolutionPaymentCost::MoveSelectedPermanents { selection, .. } => {
                    self.ids(&mut selection.card_types, "CardTypeId")
                }
                ResolutionPaymentCost::PerSelectedPermanent { cost, selection } => {
                    self.id(cost, "CostExpressionId");
                    self.ids(&mut selection.card_types, "CardTypeId");
                }
                _ => {}
            }
            self.optional(&mut value.preparation_program, "ProgramId");
            self.optional(&mut value.alternate_program, "ProgramId");
        }

        fn trigger(&mut self, value: &mut TriggerDefinition) {
            self.optional(&mut value.condition_program, "ProgramId");
            if let Some(condition) = &mut value.intervening_condition {
                match condition {
                    TriggerConditionDefinition::NoPermanents { card_types } => {
                        self.ids(card_types, "CardTypeId")
                    }
                    TriggerConditionDefinition::AttachedObjectHasKeyword { keyword } => {
                        self.id(keyword, "KeywordAbilityId")
                    }
                    TriggerConditionDefinition::SourceAttackedOrBlockedThisCombat => {}
                }
            }
            if let Some(filter) = &mut value.object_filter {
                self.target(filter);
            }
            self.condition(&mut value.observation_condition);
        }

        fn ability(&mut self, value: &mut AbilityDefinition) {
            self.id(&mut value.id, "AbilityDefinitionId");
            self.owner(&mut value.owner);
            if let Some(activation) = &mut value.activation {
                self.optional(&mut activation.mana_cost, "CostExpressionId");
                self.restrictions(&mut activation.mana_spend_restrictions);
            }
            for cost in &mut value.additional_costs {
                if let AdditionalCostDefinition::SacrificePermanent(target) = cost {
                    self.target(target);
                }
            }
            if let Some(cost) = &mut value.target_count_cost_increase {
                self.id(&mut cost.cost, "CostExpressionId");
            }
            if let Some(trigger) = &mut value.trigger {
                self.trigger(trigger);
            }
            if let Some(payment) = &mut value.resolution_payment {
                self.payment(payment);
            }
            if let Some(sacrifice) = &mut value.resolution_sacrifice {
                self.target(&mut sacrifice.predicate);
            }
            if let Some(choice) = &mut value.resolution_object_choice {
                self.target(&mut choice.predicate);
            }
            self.restrictions(&mut value.resolution_mana_spend_restrictions);
            for contribution in &mut value.static_contributions {
                self.id(&mut contribution.program, "ProgramId");
                self.ids(&mut contribution.selector.permanent_types, "CardTypeId");
                self.ids(
                    &mut contribution.selector.excluded_permanent_types,
                    "CardTypeId",
                );
                self.ids(&mut contribution.selector.subtypes, "SubtypeId");
                self.condition(&mut contribution.condition);
            }
            self.targets(&mut value.targets);
            if let Some(choice) = &mut value.mode_choice {
                for mode in &mut choice.modes {
                    self.targets(&mut mode.targets);
                    self.id(&mut mode.program, "ProgramId");
                }
            }
            self.ids(&mut value.token_definitions, "TokenDefinitionId");
            self.id(&mut value.mechanic, "MechanicId");
            self.optional(&mut value.programs.condition, "ProgramId");
            self.optional(&mut value.programs.cost, "ProgramId");
            self.optional(&mut value.programs.resolution, "ProgramId");
            self.optional(&mut value.programs.replacement, "ProgramId");
            self.ids(&mut value.programs.continuous, "ProgramId");
        }
    }

    fn record<T: Clone + std::fmt::Debug>(
        value: &T,
        key: serde_json::Value,
        visit: impl FnOnce(&mut T, &mut References),
    ) -> serde_json::Value {
        let mut value = value.clone();
        let mut references = References::default();
        visit(&mut value, &mut references);
        let residual = format!("{value:?}");
        assert_eq!(
            residual.matches("DenseId(").count(),
            references.0.len(),
            "complete record contains an unvisited catalog ID; refuse correspondence"
        );
        use sha2::Digest as _;
        let residual_sha256: String = sha2::Sha256::digest(residual.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        serde_json::json!({"key":key,"residual":residual_sha256,"references":references.0})
    }

    pub fn export(pack: &vizier_magic::CardPack) -> serde_json::Value {
        let catalog = pack.catalog();
        let ruleset = pack.ruleset();
        // The private runtime lookup indexes must be exactly the indexes rebuilt
        // from these same public definition vectors; none is omitted as authority.
        assert_eq!(
            &CatalogAssembler::from_catalog(catalog.clone())
                .finish()
                .unwrap(),
            catalog
        );
        let mut domains = serde_json::Map::new();
        macro_rules! vector {
            ($domain:literal, $values:expr, $body:expr) => {
                domains.insert(
                    $domain.into(),
                    serde_json::Value::Array($values.iter().enumerate().map($body).collect()),
                );
            };
        }
        vector!("CardDefinitionId", catalog.cards, |(index, value)| {
            assert_eq!(value.id.index() as usize, index);
            record(value, serde_json::json!(value.oracle_id), |v, r| {
                r.id(&mut v.id, "CardDefinitionId");
                r.id(&mut v.name, "CardNameId");
                r.ids(&mut v.faces, "FaceDefinitionId");
                r.id(&mut v.default_face, "FaceDefinitionId");
                r.ids(&mut v.components, "ComponentDefinitionId");
                r.id(&mut v.printing, "PrintingId");
                r.ids(&mut v.keywords, "KeywordAbilityId");
            })
        });
        vector!("FaceDefinitionId", catalog.faces, |(index, value)| {
            assert_eq!(value.id.index() as usize, index);
            record(value, serde_json::Value::Null, |v, r| {
                r.id(&mut v.id, "FaceDefinitionId");
                r.id(&mut v.card, "CardDefinitionId");
                r.id(&mut v.name, "CardNameId");
                r.id(&mut v.mana_cost, "CostExpressionId");
                r.types(&mut v.type_line);
                r.ids(&mut v.abilities, "AbilityDefinitionId");
            })
        });
        vector!("AbilityDefinitionId", catalog.abilities, |(
            index,
            value,
        )| {
            assert_eq!(value.id.index() as usize, index);
            record(value, serde_json::Value::Null, |v, r| r.ability(v))
        });
        vector!("TokenDefinitionId", catalog.tokens, |(index, value)| {
            assert_eq!(value.id.index() as usize, index);
            record(value, serde_json::Value::Null, |v, r| {
                r.id(&mut v.id, "TokenDefinitionId");
                r.id(&mut v.name, "CardNameId");
                r.id(&mut v.mana_cost, "CostExpressionId");
                r.types(&mut v.type_line);
                r.ids(&mut v.abilities, "AbilityDefinitionId");
                r.ids(&mut v.keywords, "KeywordAbilityId");
            })
        });
        vector!("ComponentDefinitionId", catalog.components, |(
            index,
            value,
        )| {
            assert_eq!(value.id.index() as usize, index);
            record(value, serde_json::Value::Null, |v, r| {
                r.id(&mut v.id, "ComponentDefinitionId");
                r.id(&mut v.card, "CardDefinitionId");
                r.id(&mut v.name, "CardNameId");
            })
        });
        vector!("PrintingId", catalog.printings, |(index, value)| {
            assert_eq!(value.id.index() as usize, index);
            let visit = |v: &mut PrintingDefinition, r: &mut References| {
                r.id(&mut v.id, "PrintingId");
                r.id(&mut v.card, "CardDefinitionId");
            };
            let mut result = record(value, serde_json::Value::Null, visit);
            result["printing"] = serde_json::json!({"id":value.id.index(),"card":value.card.index(),
                "source_schema_version":value.source_schema_version,"printing_id":value.printing_id,
                "set_code":value.set_code,"collector_number":value.collector_number,
                "games":value.games,"source_uri":value.source_uri});
            let mut invariant = value.clone();
            invariant.set_code = None;
            invariant.collector_number = None;
            result["printing_invariant"] =
                record(&invariant, serde_json::Value::Null, visit)["residual"].clone();
            result
        });
        vector!("CostExpressionId", catalog.costs, |(_, value)| record(
            value,
            serde_json::Value::Null,
            |_, _| {}
        ));
        vector!("ProgramId", catalog.programs, |(_, value)| record(
            value,
            serde_json::Value::Null,
            |_, _| {}
        ));
        macro_rules! registry {
            ($domain:literal, $value:expr) => {
                vector!($domain, $value.entries(), |(_, entry)| record(
                    entry,
                    serde_json::json!([entry.schema_version, entry.external_id]),
                    |_, _| {}
                ));
            };
        }
        registry!("SupertypeId", catalog.registries.supertypes);
        registry!("CardTypeId", catalog.registries.card_types);
        registry!("SubtypeId", catalog.registries.subtypes);
        registry!("KeywordAbilityId", catalog.registries.keywords);
        registry!("MechanicId", catalog.registries.mechanics);
        registry!("CardNameId", catalog.registries.card_names);
        let descriptors: Vec<_> = ruleset.semantics().iter().map(|entry| serde_json::json!({
            "namespace":format!("{:?}",entry.namespace),"external_id":entry.external_id,
            "schema_version":entry.schema_version,"content_hash":super::hex(entry.content_hash),
            "capabilities":format!("{:?}",entry.required_capabilities),
        })).collect();
        serde_json::json!({"contract":"card-catalog-correspondence-v1",
            "residual_encoding":"rust-derived-debug-typed-dense-ids-zeroed-sha256-v1","domains":domains,
            "ruleset":{"version":ruleset.version(),"hash":super::hex(ruleset.hash()),"descriptors":descriptors,
                "native_registry":format!("{:?}",ruleset.native_registry()),"capabilities":format!("{:?}",ruleset.capabilities())}})
    }
}

fn catalog_correspondence_export(pack: &vizier_magic::CardPack) -> serde_json::Value {
    catalog_correspondence::export(pack)
}
