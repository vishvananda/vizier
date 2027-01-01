//! Whether an object has a keyword in any form (rule 702).
//!
//! Flashback, disturb, kicker and mutate are costs that a card
//! prints, and no effect of the engine gives one. Doctor's companion is a deck
//! rule of a card. The other keywords are abilities, so the abilities of the
//! object answer. The guard
//! of a static ability reads them without the grants of static abilities: its
//! derivation has no abilities at all, and no static ability gives a card
//! outside the battlefield one of these keywords. The catalog refuses a guard
//! that asks for toxic, which a static ability can give a permanent.
//!
//! A rule can give a spell convoke, freerunning or cascade outside its characteristics, so
//! these two also read the rules that describe the spell.
//!
//! Work: one read of the object and one pass over its abilities; for convoke
//! and cascade, one pass over the live rules of spells.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefinition, ActivationSourceDisposition, CardDeckRestriction, FaceDefinition,
    GrantedCasting, PartnerAbility, StaticRestriction,
};
use vizier_rules::{
    KeywordFamilyFact, ObjectPredicate, Operation, ProhibitedAct, SpellAbility, SpellChange,
};

use super::RulesQuery;
use crate::state::{ObjectReference, ObjectRole, ObjectState, ZoneKind};

impl crate::CardPack {
    /// Whether the face prints flashback. A lowering drops the keyword name of
    /// a face that keeps the flashback cost, so the cost is the fact. Beam me
    /// up shares that face data and is not flashback.
    pub(in crate::game) fn face_prints_flashback(&self, face: &FaceDefinition) -> bool {
        let other = self.catalog().registries.keywords.id_for("Beam me up");
        face.flashback_cost.is_some()
            && other.is_none_or(|keyword| !face.keywords.contains(&keyword))
    }
}

impl RulesQuery<'_> {
    /// A face-down permanent has no ability of its face (rule 708.2a).
    pub(super) fn nonmana_activated_ability(&self, reference: &ObjectReference) -> Option<bool> {
        let reference = self.as_it_last_was(reference)?;
        let object = self.reference_object(&reference)?;
        if object
            .representation
            .card_like()
            .is_some_and(|card| card.face.face_down.is_some())
        {
            return Some(false);
        }
        self.has_ability(&reference, |ability| {
            ability.kind == vizier_content_magic::AbilityKind::Activated
                && !crate::game::effective_mana::is_mana_ability(ability)
        })
    }

    /// The ability functions in a graveyard only, so a card elsewhere keeps
    /// its own name alone.
    pub(super) fn counts_as_named(
        &self,
        reference: &ObjectReference,
        name: vizier_core::Hash256,
    ) -> Option<bool> {
        let object = self.reference_object(reference)?;
        let region = self.active_game().regions.get(object.location.region)?;
        if region.kind != ZoneKind::Graveyard {
            return Some(false);
        }
        let counts = |program: &vizier_content_magic::ProgramId| {
            self.pack
                .catalog()
                .program(*program)
                .is_some_and(|program| {
                    program.operations.iter().any(|operation| {
                        matches!(
                            operation,
                            Operation::EmitProhibition {
                                act: ProhibitedAct::CountsAsNamed,
                                predicate: Some(ObjectPredicate::CardName(named)),
                                ..
                            } if **named == name
                        )
                    })
                })
        };
        self.has_ability(reference, |ability| {
            ability.programs.continuous.iter().any(counts)
        })
    }

    pub(super) fn keyword_family(
        &self,
        reference: &ObjectReference,
        family: KeywordFamilyFact,
    ) -> Option<bool> {
        let reference = self.as_it_last_was(reference)?;
        let object = self.reference_object(&reference)?;
        // A face-down object has no name, cost or ability of its face
        // (rule 708.2a). Level up reads effective abilities, including grants
        // made after the object turned face down.
        if family != KeywordFamilyFact::LevelUp
            && object
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_some())
        {
            return Some(false);
        }
        match family {
            KeywordFamilyFact::Flashback => {
                let printed = self.prints(object, |face| self.pack.face_prints_flashback(face))?;
                if printed || !self.pack.rules_graveyard_cards() {
                    return Some(printed);
                }
                self.has_ability(&reference, |ability| {
                    ability.programs.continuous.iter().any(|program| {
                        matches!(
                            self.pack.static_restriction(*program),
                            Some(StaticRestriction::CastingAbility(
                                GrantedCasting::Flashback | GrantedCasting::FixedFlashback { .. }
                            ))
                        )
                    })
                })
            }
            KeywordFamilyFact::Disturb => self.prints(object, |face| face.disturb_cost.is_some()),
            KeywordFamilyFact::Freerunning => {
                let printed = self.prints(object, |face| face.freerunning_cost.is_some())?;
                if printed || !self.pack.runtime_index.grants_freerunning {
                    return Some(printed);
                }
                let ObjectReference::Live(spell) = reference.as_ref() else {
                    return Some(false);
                };
                crate::game::spell_change::ruled(*self, *spell, |change| {
                    matches!(
                        change,
                        SpellChange::GrantAbility(SpellAbility::Freerunning(_))
                    )
                })
                .ok()
            }
            KeywordFamilyFact::Kicker => self.prints(object, |face| {
                face.kicker_cost.is_some() || !face.kicker_additional_costs.is_empty()
            }),
            KeywordFamilyFact::Mutate => self.prints(object, |face| face.mutate.is_some()),
            KeywordFamilyFact::Cycling => self.has_ability(&reference, |ability| {
                ability.activation.as_ref().is_some_and(|activation| {
                    activation.source_disposition == ActivationSourceDisposition::Cycle
                })
            }),
            KeywordFamilyFact::Morph => self.has_ability(&reference, |ability| {
                crate::game::morph::ability_face_down_tag(self.pack, ability)
                    == Some(crate::game::morph::MORPH_FACE_DOWN)
            }),
            KeywordFamilyFact::Disguise => self.has_ability(&reference, |ability| {
                crate::game::morph::ability_face_down_tag(self.pack, ability)
                    == Some(crate::game::morph::DISGUISE_FACE_DOWN)
            }),
            KeywordFamilyFact::Toxic => self.has_ability(&reference, |ability| {
                self.pack.catalog().toxic_values(ability).next().is_some()
            }),
            KeywordFamilyFact::LevelUp => {
                let mechanic = self
                    .pack
                    .catalog()
                    .registries
                    .mechanics
                    .id_for("keyword.level_up");
                self.has_ability(&reference, |ability| {
                    ability.kind == vizier_content_magic::AbilityKind::Activated
                        && Some(ability.mechanic) == mechanic
                })
            }
            KeywordFamilyFact::Decayed => self.has_mechanic(&reference, "keyword.decayed"),
            KeywordFamilyFact::Unearth => self.has_mechanic(&reference, "card_flow.unearth"),
            KeywordFamilyFact::Modular => self.has_mechanic(&reference, "keyword.modular.entry"),
            KeywordFamilyFact::Fading => self.has_mechanic(&reference, "keyword.fading.entry"),
            KeywordFamilyFact::Exhaust => self.has_ability(&reference, |ability| {
                ability.activation.as_ref().is_some_and(|activation| {
                    activation.tracking == vizier_content_magic::ActivationTracking::Exhaust
                })
            }),
            KeywordFamilyFact::Embalm => self.has_mechanic(&reference, "card_flow.embalm"),
            KeywordFamilyFact::Eternalize => self.has_mechanic(&reference, "card_flow.eternalize"),
            KeywordFamilyFact::Warp => self.has_mechanic(&reference, "warp"),
            KeywordFamilyFact::Blitz => self.has_mechanic(&reference, "blitz"),
            KeywordFamilyFact::Foretell => self.has_mechanic(&reference, "foretell"),
            // A deck rule is a fact of the card, which no effect gives.
            KeywordFamilyFact::DoctorsCompanion => {
                let Some(card) = object.representation.card_like() else {
                    return Some(false);
                };
                let companion = CardDeckRestriction::Partner(PartnerAbility::DoctorsCompanion);
                Some(card.card_definition().is_some_and(|definition| {
                    self.pack
                        .catalog()
                        .card(definition)
                        .is_some_and(|card| card.deck_restrictions.contains(&companion))
                }))
            }
            KeywordFamilyFact::Convoke => {
                let keyword = self.pack.catalog().registries.keywords.id_for("Convoke");
                let printed = self.prints(object, |face| {
                    keyword.is_some_and(|keyword| face.keywords.contains(&keyword))
                })?;
                Some(printed || self.rule_gives(&reference, &SpellAbility::Convoke)?)
            }
            KeywordFamilyFact::Cascade => Some(
                self.has_mechanic(&reference, "casting.cascade")?
                    || self.rule_gives(&reference, &SpellAbility::Cascade)?,
            ),
        }
    }

    /// Whether a rule gives the spell this ability. A permission or a card
    /// that is no spell has none.
    fn rule_gives(&self, reference: &ObjectReference, ability: &SpellAbility) -> Option<bool> {
        let ObjectReference::Live(spell) = reference else {
            return Some(false);
        };
        let granted = SpellChange::GrantAbility(ability.clone());
        crate::game::spell_change::spell_has_change(*self, *spell, &granted).ok()
    }

    fn has_mechanic(&self, reference: &ObjectReference, name: &str) -> Option<bool> {
        let mechanic = self.pack.catalog().registries.mechanics.id_for(name);
        self.has_ability(reference, |ability| Some(ability.mechanic) == mechanic)
    }

    /// Whether the card prints what `test` asks for. Each half of a split
    /// card counts (rule 709.4).
    fn prints(&self, object: &ObjectState, test: impl Fn(&FaceDefinition) -> bool) -> Option<bool> {
        let Some(card) = object.representation.card_like() else {
            return Some(false);
        };
        // A permanent that copies another has the costs of the other one,
        // which the copy does not record. A lowering asks this of cards only.
        if card.copy.is_some() && matches!(object.role, ObjectRole::Permanent(_)) {
            return None;
        }
        // A token is no card.
        let Some(definition) = card.card_definition() else {
            return Some(false);
        };
        Some(match self.pack.split_halves(definition) {
            Some(halves) => halves
                .into_iter()
                .filter_map(|face| self.pack.catalog().face(face))
                .any(test),
            None => self.pack.default_face(definition).is_some_and(test),
        })
    }

    fn has_ability(
        &self,
        reference: &ObjectReference,
        test: impl Fn(&AbilityDefinition) -> bool,
    ) -> Option<bool> {
        let current;
        let characteristics = match reference {
            ObjectReference::Live(object) => {
                current = if self.reads_as_guard() {
                    crate::state::derive_without_static(
                        self.state,
                        self.pack.catalog(),
                        self.characteristic_rules,
                        *object,
                    )
                    .ok()?
                } else {
                    self.current_characteristics_shared(*object).ok()?
                };
                &*current
            }
            ObjectReference::LastKnown(known) => &self.last_known(*known)?.characteristics,
        };
        Some(
            characteristics
                .abilities
                .iter()
                .filter_map(|ability| self.pack.catalog().ability(*ability))
                .any(test),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::game::test_support::{
        Driver, engine_with_cardpack_and_opening, node_fixture_pack, object_in, play_land,
    };
    use crate::state::{ObjectReference, ZoneKind};
    use crate::{MagicCommand, ManaAbilityActivation};
    use vizier_core::{MatchId, PlayerId};
    use vizier_rules::KeywordFamilyFact;

    const STUDENT: &str = "0bc2875b-3a5a-4885-86b9-16ab7330ac10";
    const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
    const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
    const CARDS: &str = concat!(
        r#"{"oracle_id":"0bc2875b-3a5a-4885-86b9-16ab7330ac10","name":"Student of Warfare","layout":"leveler","mana_cost":"{W}","type_line":"Creature — Human Knight","oracle_text":"Level up {W} ({W}: Put a level counter on this. Level up only as a sorcery.)\nLEVEL 2-6\n3/3\nFirst strike\nLEVEL 7+\n4/4\nDouble strike","power":"1","toughness":"1","keywords":["First strike","Level Up","Double strike"]}"#,
        "\n",
        r#"{"oracle_id":"a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba","name":"Ornithopter","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Thopter","oracle_text":"Flying","power":"0","toughness":"2","keywords":["Flying"]}"#,
        "\n",
        r#"{"oracle_id":"bc71ebf6-2056-41f7-be35-b2e5c34afa99","name":"Plains","layout":"normal","mana_cost":"","type_line":"Basic Land — Plains","oracle_text":"({T}: Add {W}.)","keywords":[],"produced_mana":["W"]}"#,
    );

    #[test]
    fn level_up_query_reads_activated_ability_on_resolved_permanent() {
        let deck = [STUDENT, THOPTER, PLAINS, PLAINS];
        let mut engine = engine_with_cardpack_and_opening(
            MatchId([201; 16]),
            node_fixture_pack(CARDS),
            &deck,
            &deck,
            deck.len(),
        );
        let player = PlayerId(1);
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        play_land(&mut engine, &mut driver, player, PLAINS);
        let thopter = object_in(&engine, Some(player), ZoneKind::Hand, THOPTER);
        driver.commit(
            &mut engine,
            player,
            MagicCommand::CastSpell { object: thopter },
        );
        driver.resolve(&mut engine);
        let land = object_in(&engine, None, ZoneKind::Battlefield, PLAINS);
        driver.commit(
            &mut engine,
            player,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: land,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
        let student = object_in(&engine, Some(player), ZoneKind::Hand, STUDENT);
        driver.commit(
            &mut engine,
            player,
            MagicCommand::CastSpell { object: student },
        );
        driver.resolve(&mut engine);
        let student = object_in(&engine, None, ZoneKind::Battlefield, STUDENT);
        let thopter = object_in(&engine, None, ZoneKind::Battlefield, THOPTER);
        let query = engine.rules_query();
        assert_eq!(
            query.keyword_family(&ObjectReference::Live(student), KeywordFamilyFact::LevelUp),
            Some(true)
        );
        assert_eq!(
            query.keyword_family(&ObjectReference::Live(thopter), KeywordFamilyFact::LevelUp),
            Some(false)
        );
    }
}
