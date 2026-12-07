//! Will of the council reads typed selections and composes ordinary outcomes.
use crate::{AbilityAst, AbilitySpec, EffectPrimitive, EffectSpec, PermanentType};
use vizier_rules::{RegionKind, VoteDomain};

#[path = "compiler_voting_lower.rs"]
mod lower;
pub(super) use lower::{contributions, lower};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VotingSpec {
    pub(crate) domain: VoteDomain,
    pub(crate) selection: Option<VotingSelection>,
    pub(crate) outcome: VotingOutcome,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VotingSelection {
    pub region: RegionKind,
    pub types: Vec<PermanentType>,
    pub excluded: Vec<PermanentType>,
    pub not_controller: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VotingOutcome {
    OpponentResources {
        selection: VotingSelection,
    },
    VoterTurnsControl {
        selection: VotingSelection,
        exile_source: bool,
    },
    Move(RegionKind),
    Protection,
    Branches {
        first: Vec<EffectSpec>,
        second: Vec<EffectSpec>,
    },
    PerVote {
        first: Vec<EffectSpec>,
        second: Vec<EffectSpec>,
    },
}

pub(crate) fn binding(
    spec: VotingSpec,
    trigger: bool,
    per_ballot: bool,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    if !spec.domain.is_valid() {
        return None;
    }
    let effect = EffectSpec::Primitive(EffectPrimitive::ConductVote(spec));
    let ast = if trigger {
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(crate::AbilityZone::Battlefield),
            effect,
        )
    } else {
        crate::ability_spec::spell_effects(Vec::new(), vec![effect], None)
    };
    let mechanic = if per_ballot {
        "voting.councils_dilemma"
    } else {
        "voting.will_of_the_council"
    };
    Some((ast, mechanic, mechanic))
}
#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_voting_compiles() {
        let ruleset = crate::default_ruleset().unwrap();
        for (index, text, creature) in [
            (
                1,
                "Will of the council — Starting with you, each player votes for a nonland permanent you don't control. Exile each permanent with the most votes or tied for most votes.",
                false,
            ),
            (
                2,
                "Will of the council — When this creature enters, starting with you, each player votes for blue, black, red, or green. This creature gains protection from each color with the most votes or tied for most votes.",
                true,
            ),
            (
                3,
                "Will of the council — Starting with you, each player votes for time or knowledge. If time gets more votes, take an extra turn after this one. If knowledge gets more votes or the vote is tied, draw three cards.",
                false,
            ),
            (
                4,
                "Flying\nWill of the council — When this creature enters, starting with you, each player votes for an artifact, creature, or enchantment card in your graveyard. Return each card with the most votes or tied for most votes to your hand.",
                true,
            ),
        ] {
            let mut source = serde_json::json!({"oracle_id": format!("00000000-0000-0000-0000-0000000008{index:02}"), "name": "Generic Voter", "layout": "normal", "type_line": if creature { "Creature — Scout" } else { "Sorcery" }, "oracle_text": text, "keywords": if index == 4 { vec!["Flying", "Will of the council"] } else { vec!["Will of the council"] }});
            if creature {
                source["power"] = "2".into();
                source["toughness"] = "2".into();
            }
            let card = crate::compile_json_line(&source.to_string(), &ruleset)
                .unwrap_or_else(|error| panic!("voting {index}: {error:#?}"));
            let ability = card.abilities.last().unwrap();
            assert!(ability.spec.targets.is_empty());
            assert!(ability.program.operations.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ConductVote,
                    ..
                }
            )));
            ruleset.verify(&ability.program).unwrap();
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "voting {index}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }
}
