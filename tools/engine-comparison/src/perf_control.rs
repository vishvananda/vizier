//! Synchronize Linux perf with the raw game loop. Keep setup, warmup,
//! assertions and engine disposal outside the hardware counter window.
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;

pub struct Control {
    commands: File,
    acknowledgments: File,
}

impl Control {
    fn send(&mut self, command: &[u8]) {
        self.commands.write_all(command).expect("perf command");
        // Some perf versions include a trailing NUL after the newline.
        let mut ack = [0; 4];
        while ack[0] == 0 {
            self.acknowledgments
                .read_exact(&mut ack[..1])
                .expect("perf ack");
        }
        self.acknowledgments
            .read_exact(&mut ack[1..])
            .expect("perf ack");
        assert_eq!(&ack, b"ack\n");
    }
}

pub fn start(operation: &str, round: usize) -> Option<Control> {
    if round == 0 || std::env::var("VIZIER_PERF_OPERATION").ok()?.as_str() != operation {
        return None;
    }
    let dir = PathBuf::from(std::env::var_os("VIZIER_PERF_DIR").expect("perf control directory"));
    let mut control = Control {
        commands: File::options()
            .write(true)
            .open(dir.join("control"))
            .expect("perf control"),
        acknowledgments: File::open(dir.join("ack")).expect("perf acknowledgment"),
    };
    control.send(b"enable\n");
    Some(control)
}

pub fn stop(control: Option<Control>) {
    if let Some(mut control) = control {
        control.send(b"disable\n");
    }
}
