//! Selected restrictions are evaluated by the contribution matcher, not as
//! restrictions on the source or every creature its controller controls.
use super::CardPack;
use vizier_content_magic::{AbilityDefinition, ProgramId, StaticRestriction};

impl CardPack {
    /// Unselected restrictions encoded by this ability's continuous programs.
    /// Programs with a selector must go through the static contribution matcher
    /// so their subject and condition are preserved.
    pub fn ability_static_restrictions<'a>(
        &'a self,
        ability: &'a AbilityDefinition,
    ) -> impl Iterator<Item = (ProgramId, &'a StaticRestriction)> + 'a {
        ability
            .programs
            .continuous
            .iter()
            .filter(|program| {
                !ability
                    .static_contributions
                    .iter()
                    .any(|contribution| contribution.program == **program)
            })
            .filter_map(|program| Some((*program, self.static_restriction(*program)?)))
            // A casting condition, a conditional flash and a casting ability
            // are rules of the card as it is cast, which only the casting
            // check reads.
            .filter(|(_, restriction)| {
                !matches!(
                    restriction,
                    StaticRestriction::CastOnlyIf
                        | StaticRestriction::HeldAsCast
                        | StaticRestriction::FlashIfCondition
                        | StaticRestriction::CastingAbility(_)
                )
            })
    }

    /// The condition program of an "as though it had flash if" ability.
    pub(crate) fn ability_flash_condition(&self, ability: &AbilityDefinition) -> Option<ProgramId> {
        let condition = ability.programs.condition?;
        ability
            .programs
            .continuous
            .iter()
            .any(|program| {
                matches!(
                    self.static_restriction(*program),
                    Some(StaticRestriction::FlashIfCondition)
                )
            })
            .then_some(condition)
    }

    /// The condition program that a spell of this ability's card reads as its
    /// casting is completed.
    pub(crate) fn ability_held_condition(&self, ability: &AbilityDefinition) -> Option<ProgramId> {
        let condition = ability.programs.condition?;
        ability
            .programs
            .continuous
            .iter()
            .any(|program| {
                matches!(
                    self.static_restriction(*program),
                    Some(StaticRestriction::HeldAsCast)
                )
            })
            .then_some(condition)
    }

    /// The condition program of a "cast this spell only" ability.
    pub(crate) fn ability_cast_condition(&self, ability: &AbilityDefinition) -> Option<ProgramId> {
        let condition = ability.programs.condition?;
        ability
            .programs
            .continuous
            .iter()
            .any(|program| {
                matches!(
                    self.static_restriction(*program),
                    Some(StaticRestriction::CastOnlyIf)
                )
            })
            .then_some(condition)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn selected_restrictions_keep_their_subject_instead_of_leaking_to_source_or_controller()
     {
        let source = [
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f723", "name":"Generic Attack Aura", "layout":"normal", "type_line":"Enchantment — Aura", "oracle_text":"Enchant creature\nEnchanted creature can't attack."}),
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f724", "name":"Generic Army Restraint", "layout":"normal", "type_line":"Enchantment", "oracle_text":"Creatures you control can't attack."}),
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f725", "name":"Generic Licid Restraint", "layout":"normal", "type_line":"Creature — Licid", "power":"2", "toughness":"2", "oracle_text":"{W}, {T}: This creature loses this ability and becomes an Aura enchantment with enchant creature. Attach it to target creature. You may pay {W} to end this effect.\nEnchanted creature can't attack."}),
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f726", "name":"Generic Unlimited Hand", "layout":"normal", "type_line":"Enchantment", "oracle_text":"You have no maximum hand size."}),
        ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        let pack = CardPack::from_json_lines(&source).unwrap();
        let mut shared_program = None;
        for name in [
            "Generic Attack Aura",
            "Generic Army Restraint",
            "Generic Licid Restraint",
        ] {
            let id = pack.id_for_name(name).unwrap();
            let abilities = pack.abilities(id);
            let ability = abilities.last().unwrap();
            let [contribution] = ability.static_contributions.as_slice() else {
                panic!("one selected restriction");
            };
            assert_eq!(
                pack.static_restriction(contribution.program),
                Some(&StaticRestriction::CantAttack)
            );
            assert_eq!(
                pack.ability_static_restrictions(ability).count(),
                0,
                "{name}"
            );
            let program = pack.catalog().program(contribution.program).unwrap();
            if let Some(shared) = shared_program {
                assert_eq!(program, shared, "same rule, different selectors");
            }
            shared_program = Some(program);
        }
        let hand = pack.id_for_name("Generic Unlimited Hand").unwrap();
        let abilities = pack.abilities(hand);
        let ability = abilities.last().unwrap();
        assert!(ability.static_contributions.is_empty());
        assert_eq!(pack.ability_static_restrictions(ability).count(), 1);
    }
}
