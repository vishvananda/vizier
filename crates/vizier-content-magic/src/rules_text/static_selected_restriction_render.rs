use crate::{
    AbilitySource, DefinitionCatalog, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::fragments::{TokenBuilder, object_subject};
use super::super::static_render::static_subject;
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if operations == [StaticOperation::LethalDamageUsesPower] {
        let (subject, singular) = static_subject(catalog, Some(selector), false)?;
        let mut output = TokenBuilder::default();
        output.text("Lethal damage dealt to ");
        output.extend(subject);
        output.text(if singular {
            " is determined by its power rather than its toughness."
        } else {
            " is determined by their power rather than their toughness."
        });
        return Ok(Some(output.finish()));
    }
    if operations == [StaticOperation::CanBlockAnyNumber] {
        let mut output = TokenBuilder::default();
        output.extend(static_subject(catalog, Some(selector), true)?.0);
        output.text(" can block any number of creatures.");
        return Ok(Some(output.finish()));
    }
    if selector.object_relation == StaticObjectRelation::Source
        && matches!(
            operations,
            [StaticOperation::CantBeBlockedByBlockerPowerAtLeast {
                minimum_power: i64::MIN
            }]
        )
    {
        let mut output = TokenBuilder::default();
        output.extend(object_subject(catalog, face, true));
        output.text(" can't be blocked");
        output.text(".");
        return Ok(Some(output.finish()));
    }
    if selector.object_relation == StaticObjectRelation::AttachedToSource
        && let [StaticOperation::CantBeBlockedByBlockerPowerAtLeast { minimum_power }] = operations
    {
        let (subject, _) = static_subject(catalog, Some(selector), true)?;
        let mut output = TokenBuilder::default();
        output.extend(subject);
        output.text(" can't be blocked by creatures with power ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(*minimum_power),
            style: NumberStyle::Digits,
        }));
        output.text(" or greater.");
        return Ok(Some(output.finish()));
    }
    if selector.object_relation == StaticObjectRelation::Source
        && operations.len() == 1
        && operations.contains(&StaticOperation::CantBeTargetedBySpellsUnlessAttackedOrBlocked)
    {
        let mut output = TokenBuilder::default();
        output.extend(object_subject(catalog, face, true));
        output.text(" can't be the target of spells unless it attacked or blocked this turn.");
        return Ok(Some(output.finish()));
    }
    if let [
        StaticOperation::CantAttackSourceControllerUnlessPaid {
            generic_cost,
            player,
            planeswalkers,
        },
    ] = operations
    {
        let (subject, singular) = static_subject(catalog, Some(selector), true)?;
        return attack_charge(subject, singular, *generic_cost, *player, *planeswalkers).map(Some);
    }
    if selector.object_relation == StaticObjectRelation::AttachedToSource {
        let (role, cost) = match operations {
            [StaticOperation::CantAttackUnlessControllerPays { generic_cost }] => {
                ("attack", generic_cost)
            }
            [StaticOperation::CantBlockUnlessControllerPays { generic_cost }] => {
                ("block", generic_cost)
            }
            [
                StaticOperation::CantAttackUnlessControllerPays { generic_cost },
                StaticOperation::CantBlockUnlessControllerPays {
                    generic_cost: block_cost,
                },
            ] if generic_cost == block_cost => ("attack or block", generic_cost),
            _ => return Ok(None),
        };
        let (subject, _) = static_subject(catalog, Some(selector), true)?;
        let mut output = TokenBuilder::default();
        output.extend(subject);
        output.text(format!(" can't {role} unless its controller pays {{"));
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(i64::from(*cost)),
            style: NumberStyle::Digits,
        }));
        output.text("}.");
        return Ok(Some(output.finish()));
    }
    Ok(None)
}

/// A charge to attack the source's controller, their planeswalkers or both,
/// which the declaring player pays for each creature (rules 508.1h-j).
fn attack_charge(
    subject: Vec<RulesTextToken>,
    singular: bool,
    cost: u32,
    player: bool,
    planeswalkers: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let defenders = match (player, planeswalkers) {
        (true, false) => "you",
        (true, true) => "you or planeswalkers you control",
        (false, true) => "planeswalkers you control",
        (false, false) => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attack charge without a defender",
            ));
        }
    };
    let whose = if singular { "its" } else { "their" };
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(format!(
        " can't attack {defenders} unless {whose} controller pays {{"
    ));
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(cost)),
        style: NumberStyle::Digits,
    }));
    output.text(match (singular, planeswalkers) {
        (true, _) => "}.",
        (false, false) => "} for each creature they control that's attacking you.",
        (false, true) => "} for each of those creatures.",
    });
    Ok(output.finish())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn rendered(singular: bool, player: bool, planeswalkers: bool) -> Vec<RulesTextToken> {
        let subject = if singular {
            "Enchanted creature"
        } else {
            "Creatures"
        };
        attack_charge(
            vec![RulesTextToken::Text(subject.to_owned())],
            singular,
            2,
            player,
            planeswalkers,
        )
        .expect("an attack charge with a defender")
    }

    fn expected(before: &str, after: &str) -> Vec<RulesTextToken> {
        let mut output = TokenBuilder::default();
        output.text(before);
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(2),
            style: NumberStyle::Digits,
        }));
        output.text(after);
        output.finish()
    }

    pub(crate) fn renders_each_defender_of_a_group_attack_charge() {
        assert_eq!(
            rendered(false, true, false),
            expected(
                "Creatures can't attack you unless their controller pays {",
                "} for each creature they control that's attacking you."
            )
        );
        assert_eq!(
            rendered(false, true, true),
            expected(
                "Creatures can't attack you or planeswalkers you control unless their controller pays {",
                "} for each of those creatures."
            )
        );
        assert_eq!(
            rendered(false, false, true),
            expected(
                "Creatures can't attack planeswalkers you control unless their controller pays {",
                "} for each of those creatures."
            )
        );
        assert_eq!(
            rendered(true, true, false),
            expected(
                "Enchanted creature can't attack you unless its controller pays {",
                "}."
            )
        );
        assert!(attack_charge(Vec::new(), false, 2, false, false).is_err());
    }
}
