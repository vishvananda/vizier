use crate::continuation::{InvalidCursor, SequenceCursor, SequenceNext};

type Cursor = SequenceCursor<u32, u32, &'static str>;

#[derive(Debug, PartialEq, Eq)]
enum Instruction {
    Leaf(u8),
    Block(Vec<Self>),
}
fn block_at<'a>(
    mut block: &'a [Instruction],
    path: &[u32],
) -> Result<&'a [Instruction], InvalidCursor> {
    for index in path {
        let Some(Instruction::Block(children)) = block.get(*index as usize) else {
            return Err(InvalidCursor);
        };
        block = children;
    }
    Ok(block)
}
fn next<'a>(
    cursor: &mut Cursor,
    root: &'a [Instruction],
) -> Result<SequenceNext<'a, Instruction>, InvalidCursor> {
    cursor.next_with(
        root,
        |path| block_at(root, path),
        |_| Ok(false),
        |_, _| Ok(false),
        || InvalidCursor,
    )
}
fn drain(cursor: &mut Cursor, root: &[Instruction]) -> Vec<u8> {
    let mut output = vec![];
    loop {
        match next(cursor, root).unwrap() {
            SequenceNext::Instruction(index, instruction) => {
                cursor.advance().unwrap();
                match instruction {
                    Instruction::Leaf(value) => output.push(*value),
                    Instruction::Block(_) => cursor.push_frame(index, None, None),
                }
            }
            SequenceNext::End => return output,
            SequenceNext::Effect => panic!("no effect groups"),
        }
    }
}
#[test]
fn nested_cursor_resumes_without_repeating_accepted_instructions() {
    use Instruction::{Block, Leaf};
    let root = vec![
        Block(vec![Leaf(1), Block(vec![]), Block(vec![Leaf(2)])]),
        Leaf(3),
    ];
    let mut cursor = Cursor::new();
    assert_eq!(
        next(&mut cursor, &root).unwrap(),
        SequenceNext::Instruction(0, &root[0])
    );
    assert_eq!(cursor, Cursor::default()); // Fetching does not consume work.
    cursor.advance().unwrap();
    cursor.push_frame(0, None, None);
    assert!(matches!(
        next(&mut cursor, &root).unwrap(),
        SequenceNext::Instruction(0, Leaf(1))
    ));
    cursor.advance().unwrap();
    let mut restored = cursor.clone();
    assert_eq!(drain(&mut cursor, &root), vec![2, 3]);
    assert_eq!(drain(&mut restored, &root), vec![2, 3]);
    assert_eq!(cursor, restored);
    assert!(cursor.frames.is_empty());
    assert!(cursor.complete);
    assert_eq!(next(&mut cursor, &root).unwrap(), SequenceNext::End);
}
#[test]
fn iteration_restarts_before_group_completion_and_effect_pauses_unwinding() {
    use Instruction::{Block, Leaf};
    let root = vec![Block(vec![Block(vec![Leaf(7)])]), Leaf(9)];
    let mut cursor = Cursor::new();
    cursor.advance().unwrap();
    cursor.push_frame(0, None, Some("outer"));
    cursor.advance().unwrap();
    cursor.push_frame(0, Some(1), Some("inner"));
    let mut finished = vec![];
    let mut leaves = vec![];
    loop {
        let next = cursor
            .next_with(
                &root,
                |path| block_at(&root, path),
                |frame| {
                    let Some(remaining) = frame.iteration.as_mut() else {
                        return Ok(false);
                    };
                    if *remaining == 0 {
                        return Ok(false);
                    }
                    *remaining -= 1;
                    Ok(true)
                },
                |cursor, frame| {
                    finished.push(frame.group.unwrap());
                    assert_eq!(cursor.frames.len(), 2 - finished.len());
                    Ok(true)
                },
                || InvalidCursor,
            )
            .unwrap();
        match next {
            SequenceNext::Instruction(_, Leaf(value)) => {
                leaves.push(*value);
                cursor.advance().unwrap();
            }
            SequenceNext::Effect => {
                assert!(!cursor.complete);
                if finished.len() == 2 {
                    break;
                }
            }
            _ => panic!("unexpected instruction"),
        }
    }
    assert_eq!(leaves, vec![7, 7]);
    assert_eq!(finished, vec!["inner", "outer"]);
    assert_eq!(drain(&mut cursor, &root), vec![9]);
}
#[test]
fn malformed_positions_and_overflow_are_refused() {
    let root = vec![Instruction::Block(vec![])];
    let mut cursor = Cursor::new();
    cursor.root_next = 2;
    assert_eq!(next(&mut cursor, &root), Err(InvalidCursor));
    cursor.root_next = 1;
    cursor.push_frame(1, None, None);
    assert_eq!(next(&mut cursor, &root), Err(InvalidCursor));
    cursor.frames[0].path = vec![0];
    cursor.frames[0].next = 1;
    assert_eq!(next(&mut cursor, &root), Err(InvalidCursor));
    cursor.frames[0].next = u32::MAX;
    assert_eq!(cursor.advance(), Err(InvalidCursor));
    assert_eq!(cursor.frames[0].next, u32::MAX);
    cursor.frames.clear();
    cursor.root_next = u32::MAX;
    assert_eq!(cursor.advance(), Err(InvalidCursor));
    assert_eq!(cursor.root_next, u32::MAX);
}
#[test]
fn hook_errors_stop_before_later_completion_hooks() {
    let root = vec![Instruction::Block(vec![])];
    let mut cursor = Cursor::new();
    cursor.advance().unwrap();
    cursor.push_frame(0, None, None);
    let retained = cursor.clone();
    let result = cursor.next_with(
        &root,
        |path| block_at(&root, path),
        |_| Err(InvalidCursor),
        |_, _| panic!("failed iteration cannot finish"),
        || InvalidCursor,
    );
    assert_eq!(result, Err(InvalidCursor));
    assert_eq!(cursor, retained);
    let result = cursor.next_with(
        &root,
        |path| block_at(&root, path),
        |_| Ok(false),
        |_, _| Err(InvalidCursor),
        || InvalidCursor,
    );
    assert_eq!(result, Err(InvalidCursor));
    assert!(!cursor.complete);
    assert!(cursor.frames.is_empty());
}
