use std::collections::BTreeMap;

use super::query::RulesQuery;
use crate::state::{CardLikeRepresentation, GameInt, ObjectReference, ObjectRole, ObjectState};

impl crate::MagicEngine {
    /// Reads the current rules mana value of a live card for a trusted observer.
    #[must_use]
    pub fn current_mana_value(&self, object: vizier_core::ObjectId) -> Option<GameInt> {
        self.rules_query()
            .object_reference_mana_value(&ObjectReference::Live(object))
    }
}

impl RulesQuery<'_> {
    /// Evaluate mana-value parity on the specified live or retained object.
    /// Unknown and out-of-scope references do not match either parity.
    pub(in crate::game) fn object_reference_mana_value_is_odd(
        &self,
        object: &ObjectReference,
    ) -> Option<bool> {
        self.object_reference_mana_value(object)
            .map(|value| value.get() % 2 != 0)
    }

    /// Match an exact damage-source incarnation against its controller and
    /// odd mana value. Retained sources use their last-known controller; a
    /// missing or out-of-scope incarnation never follows a successor.
    pub(in crate::game) fn odd_damage_source_controlled_by(
        &self,
        source: &ObjectReference,
        controller: vizier_core::PlayerId,
    ) -> Option<bool> {
        // An ability object is not the damage source: follow its typed source
        // reference, including a retained permanent, as prevention does.
        let (source, _) = self.damage_source_reference(source).ok()?;
        let source_controller = super::trigger_reference::reference_controller(*self, &source)?;
        let odd = self.object_reference_mana_value_is_odd(&source)?;
        Some(source_controller == controller && odd)
    }

    /// The represented face's mana cost when it can be paid as a cost.
    /// An absent cost is not payable; a printed {0} has a real symbol.
    pub(in crate::game) fn payable_reference_face_mana_cost(
        &self,
        reference: &ObjectReference,
    ) -> Option<vizier_content_magic::CostExprId> {
        let cost = self.object_reference_mana_cost(reference)?;
        self.pack
            .catalog()
            .cost(cost)
            .filter(|cost| !cost.symbols.is_empty())
            .map(|_| cost)
    }

    /// The mana that pays the mana cost of the object, with each symbol as
    /// printed. A Phyrexian symbol asks for its mana. `None` is no cost.
    pub(in crate::game) fn payable_reference_mana_requirements(
        &self,
        reference: &ObjectReference,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        let cost = self.payable_reference_face_mana_cost(reference)?;
        // Rule 107.3: X is the chosen value on the stack and 0 elsewhere.
        let chosen = match &self.reference_object(reference)?.role {
            ObjectRole::Spell(spell) => spell
                .cost
                .chosen_variables
                .get(&crate::state::VariableId(0))
                .copied(),
            _ => None,
        };
        let variables =
            BTreeMap::from([(crate::state::VariableId(0), chosen.unwrap_or(GameInt::ZERO))]);
        self.pack
            .locked_cost_payment_options(cost, &variables)?
            .into_iter()
            .next()
            .map(|option| option.requirements)
    }

    pub(super) fn object_mana_cost_contains_x(
        &self,
        reference: &ObjectReference,
        object: &ObjectState,
        card: &CardLikeRepresentation,
    ) -> bool {
        if matches!(object.role, ObjectRole::ZoneCard)
            && card.copy.is_none()
            && let Some(halves) = card
                .card_definition()
                .and_then(|definition| self.pack.split_halves(definition))
        {
            // Card-zone split costs contain the symbols from both halves.
            return halves
                .into_iter()
                .any(|face| self.pack.face_has_variable_mana_cost(face));
        }
        self.object_reference_mana_cost(reference)
            .is_some_and(|cost| self.pack.cost_contains_x(cost))
    }

    /// Count distinct actual costs, comparing their symbols as multisets.
    /// An object without a mana cost contributes no cost; {0} does.
    pub(super) fn distinct_reference_mana_costs(&self, objects: &[ObjectReference]) -> Option<i64> {
        use vizier_content_magic::ManaSymbol;

        let catalog = self.pack.catalog();
        let mut distinct = std::collections::BTreeSet::new();
        for reference in objects {
            let current = self.as_it_last_was(reference)?;
            let reference = current.as_ref();
            let object = self.reference_object(reference)?;
            let card = object.representation.card_like()?;
            let mut symbols = Vec::new();
            if matches!(object.role, ObjectRole::ZoneCard)
                && card.copy.is_none()
                && let Some(halves) = card
                    .card_definition()
                    .and_then(|definition| self.pack.split_halves(definition))
            {
                for face in halves {
                    let cost = catalog.face(face)?.mana_cost;
                    symbols.extend(catalog.cost(cost)?.symbols.iter().cloned());
                }
            } else if let Some(cost) = self.object_reference_mana_cost(reference) {
                symbols.extend(catalog.cost(cost)?.symbols.iter().cloned());
            }
            if symbols.is_empty() {
                continue;
            }
            // The symbol variant and every operand form the key; no digest
            // or mana-value reduction can merge unequal costs.
            let mut key: Vec<_> = symbols
                .iter()
                .map(|symbol| match symbol {
                    ManaSymbol::Generic(n) => (0, *n, None, None),
                    ManaSymbol::Kind(kind) => (1, 0, Some(*kind), None),
                    ManaSymbol::Variable => (2, 0, None, None),
                    ManaSymbol::Snow => (3, 0, None, None),
                    ManaSymbol::Hybrid(a, b) => (4, 0, Some((*a).min(*b)), Some((*a).max(*b))),
                    ManaSymbol::Phyrexian(kind) => (5, 0, Some(*kind), None),
                    ManaSymbol::GenericHybrid(n, kind) => (6, u32::from(*n), Some(*kind), None),
                    ManaSymbol::PhyrexianHybrid(a, b) => {
                        (7, 0, Some((*a).min(*b)), Some((*a).max(*b)))
                    }
                })
                .collect();
            // Split card generic costs combine into one generic amount.
            let mut generic = None::<u64>;
            for entry in &key {
                if entry.0 == 0 {
                    generic = Some(generic.unwrap_or(0).checked_add(u64::from(entry.1))?);
                }
            }
            key.retain(|entry| entry.0 != 0);
            key.sort_unstable();
            if generic == Some(0) && !key.is_empty() {
                generic = None;
            }
            distinct.insert((generic, key));
        }
        i64::try_from(distinct.len()).ok()
    }

    /// Whether a printed symbol of the mana cost satisfies `test`. A split
    /// card outside the stack has the symbols of both halves.
    pub(super) fn object_mana_cost_has(
        &self,
        reference: &ObjectReference,
        object: &ObjectState,
        card: &CardLikeRepresentation,
        test: impl Fn(&vizier_content_magic::ManaSymbol) -> bool,
    ) -> bool {
        let catalog = self.pack.catalog();
        let costs_have = |cost| {
            catalog
                .cost(cost)
                .is_some_and(|cost| cost.symbols.iter().any(&test))
        };
        if matches!(object.role, ObjectRole::ZoneCard)
            && card.copy.is_none()
            && let Some(halves) = card
                .card_definition()
                .and_then(|definition| self.pack.split_halves(definition))
        {
            return halves
                .into_iter()
                .filter_map(|face| catalog.face(face))
                .any(|face| costs_have(face.mana_cost));
        }
        self.object_reference_mana_cost(reference)
            .is_some_and(costs_have)
    }

    /// Whether the object is a double-faced permanent with its back face up
    /// (rule 701.27g). A melded permanent shows the back faces of its cards.
    pub(super) fn is_transformed(
        &self,
        object: &ObjectState,
        card: &CardLikeRepresentation,
    ) -> bool {
        if !matches!(object.role, ObjectRole::Permanent(_)) {
            return false;
        }
        if card.face.orientation == crate::state::FaceOrientation::Transformed
            || matches!(
                &card.substrate,
                crate::state::CardSubstrate::Components {
                    arrangement: crate::state::ComponentArrangement::Melded { .. },
                    ..
                }
            )
        {
            return true;
        }
        // A modal card that entered on its back face was never turned over.
        card.card_definition()
            .and_then(|definition| self.pack.catalog().card(definition))
            .is_some_and(|definition| {
                definition.layout == vizier_content_magic::Layout::ModalDfc
                    && definition.default_face != card.face.face
            })
    }

    pub(in crate::game) fn object_reference_mana_cost(
        &self,
        object: &ObjectReference,
    ) -> Option<vizier_content_magic::CostExprId> {
        let state = self.reference_object(object)?;
        let card = state.representation.card_like()?;
        if card.face.face_down.is_some() {
            return None;
        }
        if let Some(copy) = &card.copy {
            return copy.copiable.mana_cost;
        }
        if let crate::state::CardSubstrate::Token { definition, .. } =
            &card.top_component().substrate
        {
            let cost = self.pack.catalog().token(*definition)?.mana_cost;
            return self
                .pack
                .catalog()
                .cost(cost)
                .filter(|cost| !cost.symbols.is_empty())
                .map(|_| cost);
        }
        if matches!(
            &card.substrate,
            crate::state::CardSubstrate::Components {
                arrangement: crate::state::ComponentArrangement::Melded { .. },
                ..
            }
        ) {
            return None;
        }
        self.pack
            .catalog()
            .face(card.face.face)
            .map(|face| face.mana_cost)
    }

    pub(in crate::game) fn object_reference_mana_value(
        &self,
        object: &ObjectReference,
    ) -> Option<GameInt> {
        let state = self.reference_object(object)?;
        let card = state.representation.card_like()?;
        if card.face.face_down.is_some() {
            return Some(GameInt::ZERO);
        }
        if let Some(copy) = &card.copy {
            let x = match &state.role {
                ObjectRole::Spell(spell) => spell
                    .cost
                    .chosen_variables
                    .get(&crate::state::VariableId(0))
                    .copied()
                    .unwrap_or(GameInt::ZERO)
                    .get(),
                _ => 0,
            };
            // The back face of a nonmodal double-faced token has the mana
            // value of its front face (rule 712.8e).
            let front = card.face.orientation == crate::state::FaceOrientation::Transformed
                && copy.other_face_nonmodal;
            let cost = match copy.other_face.as_deref().filter(|_| front) {
                Some(front) => front.mana_cost,
                None => copy.copiable.mana_cost,
            };
            return Some(
                cost.map_or(Some(0), |cost| self.pack.catalog().cost_mana_value(cost, x))?
                    .into(),
            );
        }
        if let crate::state::CardSubstrate::Token { definition, .. } =
            &card.top_component().substrate
        {
            let cost = self.pack.catalog().token(*definition)?.mana_cost;
            return self
                .pack
                .catalog()
                .cost_mana_value(cost, 0)
                .map(GameInt::new);
        }
        if matches!(
            &card.substrate,
            crate::state::CardSubstrate::Components {
                arrangement: crate::state::ComponentArrangement::Melded { .. },
                ..
            }
        ) {
            return super::query_meld_mana_value::value(*self, card);
        }
        match &state.role {
            ObjectRole::Spell(spell) => self
                .pack
                .mana_value(card.face.face, &spell.cost.chosen_variables),
            ObjectRole::ZoneCard => {
                let variables = BTreeMap::new();
                if let Some([left, right]) = card
                    .card_definition()
                    .and_then(|definition| self.pack.split_halves(definition))
                {
                    // Both halves contribute to a split card's value outside the stack.
                    self.pack
                        .mana_value(left, &variables)?
                        .checked_add(self.pack.mana_value(right, &variables)?)
                        .ok()
                } else {
                    self.pack.mana_value(card.face.face, &variables)
                }
            }
            _ => self.pack.mana_value(card.face.face, &BTreeMap::new()),
        }
    }
}

#[cfg(test)]
mod payable_face_tests {
    use super::*;
    use crate::game::test_support::{engine_with_card_source_and_opening, object_in};
    use crate::state::{Color, ManaRequirement, ZoneKind};
    use vizier_content_magic::{ActivationManaCost, ManaKind, ManaSymbol};
    use vizier_core::{MatchId, PlayerId};

    #[test]
    fn distinct_costs_compare_symbols_and_ignore_absent_cost() {
        let ids = [
            "00000000-0000-4000-8000-00000000a201",
            "00000000-0000-4000-8000-00000000a202",
            "00000000-0000-4000-8000-00000000a203",
            "00000000-0000-4000-8000-00000000a204",
            "00000000-0000-4000-8000-00000000a205",
            "00000000-0000-4000-8000-00000000a206",
        ];
        let costs = ["{2}{B}", "{B}{2}", "{1}{B}{B}", "{0}", "", "{X}{B}"];
        let cards = ids
            .iter()
            .zip(costs)
            .enumerate()
            .map(|(i, (id, cost))| {
                serde_json::json!({"oracle_id":id,"name":format!("Cost Test {i}"),
                "layout":"normal","mana_cost":cost,"type_line":"Creature — Demon",
                "oracle_text":"","power":"1","toughness":"1"})
                .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n");
        let engine =
            engine_with_card_source_and_opening(MatchId([165; 16]), &cards, &ids, &ids, ids.len());
        let refs: Vec<_> = ids
            .iter()
            .map(|id| {
                ObjectReference::Live(object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, id))
            })
            .collect();
        let query = engine.rules_query();
        assert_eq!(query.distinct_reference_mana_costs(&refs), Some(4));
        assert_eq!(query.distinct_reference_mana_costs(&refs[..2]), Some(1));
        assert_eq!(query.distinct_reference_mana_costs(&refs[3..5]), Some(1));
        assert_eq!(query.distinct_reference_mana_costs(&[]), Some(0));
    }

    #[test]
    fn split_cost_combines_generic_symbols() {
        const SPLIT: &str = "00000000-0000-4000-8000-00000000a211";
        const WHOLE: &str = "00000000-0000-4000-8000-00000000a212";
        let cards = [
            serde_json::json!({"oracle_id":SPLIT,"name":"Split A // Split B","layout":"split",
                "card_faces":[{"name":"Split A","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"Draw a card."},
                    {"name":"Split B","mana_cost":"{1}{R}","type_line":"Sorcery","oracle_text":"You gain 2 life."}]}),
            serde_json::json!({"oracle_id":WHOLE,"name":"Combined Cost","layout":"normal",
                "mana_cost":"{2}{U}{R}","type_line":"Creature — Demon","oracle_text":"","power":"1","toughness":"1"}),
        ].map(|card| card.to_string()).join("\n");
        let ids = [SPLIT, WHOLE];
        let engine = engine_with_card_source_and_opening(MatchId([166; 16]), &cards, &ids, &ids, 2);
        let refs: Vec<_> = ids
            .iter()
            .map(|id| {
                ObjectReference::Live(object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, id))
            })
            .collect();
        assert_eq!(
            engine.rules_query().distinct_reference_mana_costs(&refs),
            Some(1)
        );
    }

    #[test]
    fn printed_zero_cost_is_payable_but_absent_cost_is_not() {
        const ZERO: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
        const COLORED: &str = "758aeca5-6ef3-4463-a65a-66b39289cc86";
        const LAND: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
        const SPLIT: &str = "00000000-0000-4000-8000-00000000a127";
        let cards = [
            serde_json::json!({"oracle_id":ZERO,"name":"Ornithopter","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Thopter","oracle_text":"Flying","power":"0","toughness":"2","keywords":["Flying"]}),
            serde_json::json!({"oracle_id":COLORED,"name":"Char-Rumbler","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Creature — Elemental","oracle_text":"Double strike\n{R}: This creature gets +1/+0 until end of turn.","power":"-1","toughness":"3","keywords":["Double strike"]}),
            serde_json::json!({"oracle_id":LAND,"name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)"}),
            serde_json::json!({"oracle_id":SPLIT,"name":"Generic Start // Generic End","layout":"split","card_faces":[{"name":"Generic Start","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"You gain 1 life."},{"name":"Generic End","mana_cost":"{0}","type_line":"Instant","oracle_text":"Aftermath\nYou gain 3 life."}]}),
        ].map(|card| card.to_string()).join("\n");
        let deck = [ZERO, COLORED, LAND, SPLIT];
        let engine =
            engine_with_card_source_and_opening(MatchId([164; 16]), &cards, &deck, &deck, 4);
        let player = PlayerId(1);
        let query = engine.rules_query();
        let cost = |oracle| {
            let object = object_in(&engine, Some(player), ZoneKind::Hand, oracle);
            query.payable_reference_face_mana_cost(&ObjectReference::Live(object))
        };
        let zero = cost(ZERO).expect("printed zero cost");
        let colored = cost(COLORED).expect("printed colored cost");
        assert_eq!(
            engine.pack.catalog().cost(zero).unwrap().symbols,
            [ManaSymbol::Generic(0)]
        );
        assert_eq!(
            engine.pack.catalog().cost(colored).unwrap().symbols,
            [
                ManaSymbol::Generic(2),
                ManaSymbol::Kind(ManaKind::Red),
                ManaSymbol::Kind(ManaKind::Red),
            ]
        );
        assert!(cost(LAND).is_none());

        // Exercise the actual activation-cost resolver against each distinct
        // source; the granting ability is not a substitute for its source.
        let definition = engine.pack.id_for_oracle(COLORED).unwrap();
        let mut ability = engine
            .pack
            .abilities(definition)
            .into_iter()
            .find(|ability| ability.activation.is_some())
            .unwrap()
            .clone();
        let activation = ability.activation.as_mut().unwrap();
        activation.mana_cost = None;
        activation.dynamic_mana_cost = Some(ActivationManaCost::SourceObjectManaCost);
        let vars = std::collections::BTreeMap::new();
        let source = |oracle| object_in(&engine, Some(player), ZoneKind::Hand, oracle);
        assert_eq!(
            engine.locked_activation_mana_cost_for_source(source(ZERO), &ability, &vars),
            Some(vec![ManaRequirement::Generic(0.into())])
        );
        assert_eq!(
            engine.locked_activation_mana_cost_for_source(source(COLORED), &ability, &vars),
            Some(vec![
                ManaRequirement::Generic(2.into()),
                ManaRequirement::Colored(Color::Red, 1.into()),
                ManaRequirement::Colored(Color::Red, 1.into()),
            ])
        );
        assert_eq!(
            engine.locked_activation_mana_cost_for_source(source(LAND), &ability, &vars),
            None
        );
        assert_eq!(
            engine.locked_activation_mana_cost_for_source(source(SPLIT), &ability, &vars),
            None,
            "a split card must not be charged for only one half"
        );
    }
}

pub(crate) mod meld_value {
    //! A meld result has the combined mana value of its two physical fronts.
    use crate::game::query::RulesQuery;
    use crate::state::{CardLikeRepresentation, CardSubstrate, ComponentArrangement, GameInt};

    pub(crate) fn value(query: RulesQuery<'_>, card: &CardLikeRepresentation) -> Option<GameInt> {
        let CardSubstrate::Components {
            components,
            arrangement: ComponentArrangement::Melded { result },
            ..
        } = &card.substrate
        else {
            return None;
        };
        let pair = query.pack.catalog().meld_pair(*result)?;
        if components.len() != 2 {
            return None;
        }
        let mut sum = GameInt::ZERO;
        for definition in pair.parts {
            let face = query.pack.catalog().card(definition)?.default_face;
            sum = sum
                .checked_add(
                    query
                        .pack
                        .mana_value(face, &std::collections::BTreeMap::new())?,
                )
                .ok()?;
        }
        Some(sum)
    }

    #[cfg(test)]
    pub(crate) fn assert_combined_value(
        state: &crate::state::MagicState,
        pack: &crate::CardPack,
        rules: &crate::state::CharacteristicRules,
        object: vizier_core::ObjectId,
    ) {
        let query = RulesQuery::new(state, pack, rules);
        assert_eq!(
            query.object_reference_mana_value(&crate::state::ObjectReference::Live(object)),
            Some(3.into())
        );
        assert_copy_values(state, pack, rules, object);
    }

    #[cfg(test)]
    fn assert_copy_values(
        state: &crate::state::MagicState,
        pack: &crate::CardPack,
        rules: &crate::state::CharacteristicRules,
        object: vizier_core::ObjectId,
    ) {
        use crate::state::{CopyState, ObjectReference, Representation, derive_copiable_values};
        use vizier_core::ValidateDomain;
        let joined = derive_copiable_values(state, pack.catalog(), rules, object).unwrap();
        assert_eq!(
            joined
                .mana_cost
                .and_then(|cost| pack.catalog().cost_mana_value(cost, 0)),
            Some(0)
        );
        let mut copied = state.clone();
        let mut values = joined.clone();
        let face = pack
            .catalog()
            .card(pack.id_for_name("Generic Meld Right").unwrap())
            .unwrap()
            .default_face;
        values.mana_cost = Some(pack.catalog().face(face).unwrap().mana_cost);
        for (copiable, expected) in [(values, 2), (joined, 0)] {
            let Representation::CardLike(card) =
                &mut copied.objects_mut().get_mut(object).unwrap().representation
            else {
                unreachable!()
            };
            card.copy = Some(Box::new(CopyState {
                copiable,
                copied_from: ObjectReference::Live(object),
                creator: None,
                established_at: state.next_timestamp,
                beneath: Vec::new(),
                other_face: None,
                other_face_nonmodal: false,
            }));
            let query = RulesQuery::new(&copied, pack, rules);
            assert_eq!(
                query.object_reference_mana_value(&ObjectReference::Live(object)),
                Some(expected.into())
            );
            assert_eq!(
                derive_copiable_values(&copied, pack.catalog(), rules, object)
                    .unwrap()
                    .mana_cost,
                query.object_reference_mana_cost(&ObjectReference::Live(object))
            );
            copied.validate().unwrap();
        }
    }
}
