//! Combat damage life loss measured from the trigger controller's graveyard.

use std::collections::BTreeSet;

use crate::{PermanentType, TriggerPlayer};
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

pub(super) fn lower(player: TriggerPlayer, card_type: PermanentType) -> Option<Program> {
    (player == TriggerPlayer::AnyPlayer).then_some(())?;
    let damaged_player = Register::new(0, ValueType::Player);
    let controller = Register::new(1, ValueType::Player);
    let graveyard = Register::new(2, ValueType::Region);
    let type_bit = Register::new(3, ValueType::Int);
    let cards = Register::new(4, ValueType::ObjectSet);
    let count = Register::new(5, ValueType::Int);
    let loss = Register::new(6, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![damaged_player, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::LifeChangeProposal,
            Capability::RegionQuery,
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(controller),
            },
            Operation::ConstInt {
                out: type_bit,
                value: i64::from(card_type.runtime_bit()),
            },
            Operation::Select {
                out: cards,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![graveyard, type_bit],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![cards],
            },
            Operation::CheckedNegate {
                out: loss,
                input: count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![damaged_player, loss],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{Operation, PermanentType, ProposalKind, SelectorKind};

    pub(crate) fn assert_parses_and_lowers_combat_damage_graveyard_life_loss() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009827","name":"Generic Graveyard Duelist","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Warrior","oracle_text":"Deathtouch (Any amount of damage this deals to a creature is enough to destroy it.)\nWhenever this creature deals combat damage to a player, that player loses life equal to the number of creature cards in your graveyard.","keywords":["Deathtouch"],"power":"1","toughness":"4"}"#;
        let compiled = crate::compile_json_line(source, &ruleset).expect("combat damage trigger");
        assert_eq!(compiled.card.keywords, ["Deathtouch"]);
        assert_eq!(compiled.abilities.len(), 1);
        let types = PermanentType::Creature.runtime_bit();
        assert!(compiled.abilities[0].program.operations.windows(3).any(|ops| matches!(ops, [
            Operation::ResolveRegion {out: zone, kind: vizier_rules::RegionKind::Graveyard, owner: Some(_)},
            Operation::Select {out: candidates, selector: SelectorKind::ObjectsInRegion, inputs, ..},
            Operation::SelectMatching {objects, predicate: vizier_rules::ObjectPredicate::CardTypes(mask), ..},
        ] if inputs == &[*zone] && candidates == objects && *mask == types)));
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| {
                    matches!(
                        operation,
                        Operation::ProposeEvent {
                            kind: ProposalKind::LifeChange,
                            ..
                        }
                    )
                })
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("artifact-valid combat damage trigger");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            "Deathtouch\nWhenever this creature deals combat damage to a player, that player loses life equal to the number of creature cards in your graveyard."
        );
    }
}
