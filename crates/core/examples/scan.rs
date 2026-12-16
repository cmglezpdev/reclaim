//! Measures every item on this Mac and prints each size and the total time.
//!
//! Run with `cargo run --release -p reclaim-core --example scan`.

use std::cell::Cell;
use std::ops::ControlFlow;
use std::time::Instant;

use reclaim_core::{Registry, ScanEvent, scan};

fn main() {
    let registry = Registry::with_defaults().expect("failed to start the Reclaim engine");
    let items = registry.items();
    // `scan` takes an `Fn` callback, which cannot mutate captured variables; `Cell` can.
    let (total_bytes, total_files) = (Cell::new(0), Cell::new(0));
    let started = Instant::now();
    let _ = scan(&items, |event| {
        if let ScanEvent::Measured {
            id,
            size,
            files,
            unreadable,
        } = event
        {
            total_bytes.set(total_bytes.get() + size.0);
            total_files.set(total_files.get() + files);
            println!(
                "{:>14} B {files:>8} files {unreadable:>4} unreadable  {id:?}",
                size.0
            );
        }
        ControlFlow::Continue(())
    });
    println!(
        "{} items, {} files, {} bytes in {:.2?}",
        items.len(),
        total_files.get(),
        total_bytes.get(),
        started.elapsed()
    );
}
