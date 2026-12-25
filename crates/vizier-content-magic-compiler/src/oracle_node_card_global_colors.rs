//! The color changes that a card makes in every zone, as one ability.

use super::{FaceRefusal, NodeAbility, NodeLine, oracle_node};

/// Complete global procedures from independently lowered operands. A shared
/// grammar source range proves that the zone pieces belong to one ability.
pub(super) fn bind(
    abilities: &mut Vec<NodeLine>,
    facts: &[(usize, oracle_node::chosen_color::Fact)],
    ranges: &[Option<std::ops::Range<usize>>],
    unique_entry_color: bool,
) -> Result<(), FaceRefusal> {
    use oracle_node::chosen_color;
    let mut groups: Vec<Vec<(usize, chosen_color::Fact)>> = Vec::new();
    for &(ordinal, fact) in facts {
        let range = ranges
            .get(ordinal)
            .and_then(Option::as_ref)
            .ok_or(FaceRefusal::Declaration)?;
        if let Some(group) = groups.last_mut()
            && group.last().is_some_and(|(previous, _)| {
                *previous + 1 == ordinal && ranges[*previous].as_ref() == Some(range)
            })
        {
            group.push((ordinal, fact));
        } else {
            groups.push(vec![(ordinal, fact)]);
        }
    }
    for group in groups.into_iter().rev() {
        let first = group[0].0;
        let change = group[0].1.change;
        let mask = group[0].1.colors;
        if !valid(&group.iter().map(|(_, fact)| *fact).collect::<Vec<_>>())
            || (change == chosen_color::Change::AddChosen && !unique_entry_color)
            || group.iter().any(|(index, _)| {
                abilities
                    .get(*index)
                    .is_none_or(|line| line.line != abilities[first].line)
            })
        {
            return Err(FaceRefusal::Declaration);
        }
        abilities[first].ability = NodeAbility::Static(chosen_color::program(change, mask));
        for (index, _) in group.into_iter().skip(1).rev() {
            abilities.remove(index);
        }
    }
    Ok(())
}

fn valid(facts: &[oracle_node::chosen_color::Fact]) -> bool {
    use oracle_node::chosen_color::{Change, Region};
    let Some(first) = facts.first() else {
        return false;
    };
    let change = first.change;
    let mask = first.colors;
    match change {
        Change::AddChosen => {
            facts.len() == 3
                && facts
                    .iter()
                    .all(|fact| fact.change == change && fact.colors.is_none())
                && [
                    Region::OutsideBattlefield,
                    Region::Stack,
                    Region::Battlefield,
                ]
                .iter()
                .all(|region| facts.iter().filter(|fact| fact.region == *region).count() == 1)
        }
        Change::ColorlessDamage => {
            facts.len() == 2
                && mask.is_some()
                && facts
                    .iter()
                    .all(|fact| fact.change == change && fact.colors == mask)
                && [Region::Stack, Region::Battlefield]
                    .iter()
                    .all(|region| facts.iter().filter(|fact| fact.region == *region).count() == 1)
        }
    }
}

#[cfg(test)]
#[test]
fn global_color_binding_refuses_incomplete_or_mismatched_operands() {
    use oracle_node::chosen_color::{Change, Fact, Region};
    let battlefield = Fact {
        region: Region::Battlefield,
        change: Change::ColorlessDamage,
        colors: Some(4),
    };
    let stack = Fact {
        region: Region::Stack,
        change: Change::ColorlessDamage,
        colors: Some(4),
    };
    assert!(valid(&[battlefield, stack]));
    assert!(!valid(&[battlefield]));
    assert!(!valid(&[
        battlefield,
        Fact {
            colors: Some(8),
            ..stack
        }
    ]));
    assert!(!valid(&[battlefield, battlefield]));
    let field = Fact {
        region: Region::Battlefield,
        change: Change::AddChosen,
        colors: None,
    };
    let outside = Fact {
        region: Region::OutsideBattlefield,
        ..field
    };
    let spells = Fact {
        region: Region::Stack,
        ..field
    };
    assert!(valid(&[outside, spells, field]));
    assert!(!valid(&[outside, field]));
}
