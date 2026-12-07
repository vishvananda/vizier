use crate::ManaColor;

/// How a mana ability reads a kind recorded on its own source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManaKindSource {
    NotedInteger(u16),
    ChosenColor,
}

/// Ways to allocate mana measured from a single object's mana value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManaValueOutput {
    Fixed(ManaColor),
    Combination([ManaColor; 2]),
    ChosenColor,
}

pub(crate) fn repeated_mana_outputs(colors: &[ManaColor], amount: u32) -> Vec<Vec<ManaColor>> {
    let amount = usize::try_from(amount).expect("bounded mana amount fits usize");
    colors.iter().map(|color| vec![*color; amount]).collect()
}

pub(crate) fn single_mana_output(output: &[ManaColor]) -> Option<(ManaColor, u32)> {
    let color = *output.first()?;
    output.iter().all(|candidate| *candidate == color).then(|| {
        (
            color,
            u32::try_from(output.len()).expect("bounded mana output length fits u32"),
        )
    })
}

pub(crate) fn uniform_mana_outputs(outputs: &[Vec<ManaColor>]) -> Option<(Vec<ManaColor>, u32)> {
    let (_, amount) = single_mana_output(outputs.first()?)?;
    let colors = outputs
        .iter()
        .map(|output| {
            let (color, candidate_amount) = single_mana_output(output)?;
            (candidate_amount == amount).then_some(color)
        })
        .collect::<Option<Vec<_>>>()?;
    Some((colors, amount))
}
