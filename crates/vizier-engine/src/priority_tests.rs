use super::{AfterPass, Rules, StateAccess, after_pass};
use std::cell::Cell;

struct Window {
    ring: Vec<u8>,
    holder: u8,
    passed: Vec<u8>,
    stack: Vec<u32>,
    top_reads: Cell<usize>,
    successor_reads: Cell<usize>,
}
impl Window {
    fn new(ring: Vec<u8>, stack: Vec<u32>) -> Self {
        Self {
            holder: ring[0],
            ring,
            stack,
            passed: vec![],
            top_reads: Cell::new(0),
            successor_reads: Cell::new(0),
        }
    }
}
impl StateAccess for Window {
    type Player = u8;
    type StackObject = u32;
    fn holder(&self) -> u8 {
        self.holder
    }
    fn passed(&self) -> &[u8] {
        &self.passed
    }
    fn participants(&self) -> usize {
        self.ring.len()
    }
    fn stack_top(&self) -> Option<u32> {
        self.top_reads.set(self.top_reads.get() + 1);
        self.stack.last().copied()
    }
}
impl Rules for Window {
    fn next_player(&self, current: u8) -> u8 {
        self.successor_reads.set(self.successor_reads.get() + 1);
        let index = self.ring.iter().position(|p| *p == current).unwrap();
        self.ring[(index + 1) % self.ring.len()]
    }
}

#[test]
fn a_full_round_resolves_only_the_top_after_following_the_game_ring() {
    for ring in [vec![9], vec![9, 3], vec![9, 7, 3], vec![3, 7, 9]] {
        let mut window = Window::new(ring.clone(), vec![41, 72]);
        for (index, actor) in ring.iter().copied().enumerate() {
            let decision = after_pass(&window, actor).unwrap();
            if index + 1 == ring.len() {
                assert_eq!(decision, AfterPass::Resolve(72));
                assert_eq!(window.top_reads.get(), 1);
                assert_eq!(window.successor_reads.get(), ring.len() - 1);
            } else {
                assert_eq!(
                    decision,
                    AfterPass::Handoff {
                        holder: ring[index + 1],
                        passed: ring[..=index].to_vec(),
                    }
                );
                assert_eq!(window.top_reads.get(), 0);
                let AfterPass::Handoff { holder, passed } = decision else {
                    panic!("handoff")
                };
                window.holder = holder;
                window.passed = passed;
            }
        }
        // Planning never consumes the object or mutates the caller's window.
        assert_eq!(window.stack, [41, 72]);
    }
}

#[test]
fn empty_stack_advancement_waits_for_every_remaining_participant() {
    let mut window = Window::new(vec![9, 7, 3], vec![]);
    assert_eq!(
        after_pass(&window, 9),
        Some(AfterPass::Handoff {
            holder: 7,
            passed: vec![9]
        })
    );
    window.holder = 3;
    window.passed = vec![9];
    // The game has removed the departing seat and supplied its surviving ring.
    window.ring = vec![9, 3];
    assert_eq!(after_pass(&window, 3), Some(AfterPass::EmptyStack));
    assert_eq!(window.top_reads.get(), 1);
    assert_eq!(window.successor_reads.get(), 1);
}

#[test]
fn refused_and_repeated_passes_cannot_prematurely_dispatch_the_stack() {
    let mut window = Window::new(vec![9, 3, 7], vec![72]);
    assert_eq!(after_pass(&window, 3), None);
    assert_eq!(window.top_reads.get(), 0);
    assert_eq!(window.successor_reads.get(), 0);
    window.passed = vec![9];
    assert_eq!(
        after_pass(&window, 9),
        Some(AfterPass::Handoff {
            holder: 3,
            passed: vec![9]
        })
    );
    assert_eq!(window.top_reads.get(), 0);
    window.ring.clear();
    assert_eq!(after_pass(&window, 9), None);
    assert_eq!(window.top_reads.get(), 0);
    assert_eq!(window.successor_reads.get(), 1);
}
