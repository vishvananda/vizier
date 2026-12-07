//! Bounded ordered card selections. Ordering is a semantic choice when cards
//! are placed on a library bottom; never sort the selected action afterward.
use crate::AnalysisHandle;

pub(super) fn ordered<F: FnMut(Vec<AnalysisHandle>)>(
    cards: &[AnalysisHandle],
    minimum: usize,
    maximum: usize,
    limit: usize,
    mut emit: F,
) -> bool {
    let mut remaining = limit;
    let mut selected = Vec::new();
    for count in minimum..=maximum.min(cards.len()) {
        if !visit(cards, &mut selected, count, &mut remaining, &mut emit) {
            return false;
        }
    }
    true
}

fn visit<F: FnMut(Vec<AnalysisHandle>)>(
    cards: &[AnalysisHandle],
    selected: &mut Vec<AnalysisHandle>,
    target: usize,
    remaining: &mut usize,
    emit: &mut F,
) -> bool {
    if selected.len() == target {
        if *remaining == 0 {
            return false;
        }
        emit(selected.clone());
        *remaining -= 1;
        return true;
    }
    for card in cards {
        if selected.contains(card) {
            continue;
        }
        selected.push(*card);
        let complete = visit(cards, selected, target, remaining, emit);
        selected.pop();
        if !complete {
            return false;
        }
    }
    true
}
