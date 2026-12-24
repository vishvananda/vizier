//! A draw or life query observes earlier instructions after replacements
//! and prevention have been applied (rule 608.2c).
use vizier_rules::{Capability, Operation, Program, QueryKind};

pub(super) fn requires_staging(program: &Program) -> bool {
    let changes_life = program.required_capabilities.iter().any(|capability| {
        matches!(
            capability,
            Capability::LifeChangeProposal | Capability::DamageProposal
        )
    });
    reads_history(&program.operations, changes_life, false)
}

// A read that computes the first change needs no committed prefix. For
// example, each subgame participant's life is read to compute their loss.
fn reads_history(operations: &[Operation], changes_life: bool, mut prior_effect: bool) -> bool {
    operations.iter().any(|operation| {
        let stage = match operation {
            Operation::Query {
                kind: QueryKind::PlayerCardsDrawnThisTurn,
                ..
            } => true,
            Operation::Query {
                kind:
                    QueryKind::PlayerGainedLifeThisTurn
                    | QueryKind::PlayerLifeGainedThisTurn
                    | QueryKind::PlayerLifeTotal,
                ..
            } => changes_life && prior_effect,
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                reads_history(then_operations, changes_life, prior_effect)
                    || reads_history(else_operations, changes_life, prior_effect)
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                reads_history(operations, changes_life, prior_effect)
            }
            _ => false,
        };
        prior_effect |= !super::read_only_operation(operation);
        stage
    })
}

#[cfg(test)]
pub(super) mod tests {
    pub(in crate::game) fn entry_draw_is_admitted_to_the_cursor_and_keeps_the_cast_predecessor() {
        const ID: &str = "00000000-0000-4000-8000-00000000cc03";
        let source = serde_json::json!({
            "oracle_id": ID, "name": "Generic Entry Payment Observer", "layout": "normal",
            "type_line": "Creature", "power": "2", "toughness": "3", "mana_cost": "{3}",
            "oracle_text": "Converge — When this creature enters, you may draw X cards, where X is the number of colors of mana spent to cast this spell. If you draw one or more cards this way, discard two cards.",
        }).to_string();
        let pack = crate::CardPack::from_json_lines(&source).unwrap();
        let ability = &pack.catalog().abilities[0];
        let program = pack
            .catalog()
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert!(super::requires_staging(program));
        assert!(super::super::handles(program));
        assert!(super::super::supports_invocation(ability, program));
        assert_eq!(
            ability.trigger.as_ref().unwrap().captures,
            [vizier_content_magic::TriggerCapture::ZoneChangePredecessor]
        );
        assert!(
            ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::OptionalResolution)
        );
        // Ordinary draws still use their existing owner unless replacements
        // require the instruction cursor.
        let ordinary = crate::CardPack::from_json_lines(
            &serde_json::json!({
                "oracle_id": ID, "name": "Generic Draw", "layout": "normal",
                "type_line": "Sorcery", "oracle_text": "Draw a card.",
            })
            .to_string(),
        )
        .unwrap();
        let ability = &ordinary.catalog().abilities[0];
        let program = ordinary
            .catalog()
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert!(!super::requires_staging(program));
        assert!(!super::super::handles(program));
    }
}
