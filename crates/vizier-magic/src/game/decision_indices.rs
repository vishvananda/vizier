//! Finite combinations/permutations over one production selection domain.
#[derive(Clone, Copy)]
pub(super) struct Shape {
    pub count: usize,
    pub minimum: usize,
    pub maximum: usize,
    pub ordered: bool,
    pub repeated: bool,
}

pub(super) fn prefix(shape: Shape, limit: usize) -> Vec<Vec<usize>> {
    let mut answers = Vec::new();
    for size in shape.minimum..=shape.maximum {
        let mut indices = if shape.repeated {
            vec![0; size]
        } else {
            (0..size).collect()
        };
        loop {
            if answers.len() == limit {
                return answers;
            }
            answers.push(indices.clone());
            if !advance(&mut indices, shape) {
                break;
            }
        }
    }
    answers
}

fn advance(indices: &mut [usize], shape: Shape) -> bool {
    if shape.ordered && !shape.repeated {
        return permutation(indices, shape.count);
    }
    for position in (0..indices.len()).rev() {
        let maximum = if shape.repeated {
            shape.count - 1
        } else {
            shape.count - indices.len() + position
        };
        if indices[position] == maximum {
            continue;
        }
        indices[position] += 1;
        for next in position + 1..indices.len() {
            indices[next] = if shape.ordered {
                0
            } else if shape.repeated {
                indices[position]
            } else {
                indices[next - 1] + 1
            };
        }
        return true;
    }
    false
}

fn permutation(indices: &mut [usize], count: usize) -> bool {
    let mut used = vec![false; count];
    for index in indices.iter() {
        used[*index] = true;
    }
    for position in (0..indices.len()).rev() {
        used[indices[position]] = false;
        let Some(next) = (indices[position] + 1..count).find(|candidate| !used[*candidate]) else {
            continue;
        };
        indices[position] = next;
        used[next] = true;
        let mut candidate = 0;
        for index in &mut indices[position + 1..] {
            while used[candidate] {
                candidate += 1;
            }
            *index = candidate;
            used[candidate] = true;
        }
        return true;
    }
    false
}
