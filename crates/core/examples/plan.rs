//! Lists every item on this Mac and plans cleaning each one. Touches nothing.
//!
//! Run with `cargo run --release -p reclaim-core --example plan`.
//! Prefix it with `env -i HOME="$HOME" SHELL="$SHELL"` to see what an app
//! opened from the Finder finds.

use std::time::Instant;

use reclaim_core::{Registry, StepAction, plan};

fn main() {
    let started = Instant::now();
    let registry = Registry::with_defaults().expect("failed to start the Reclaim engine");
    let items = registry.items();
    println!("{} items listed in {:.2?}", items.len(), started.elapsed());

    for item in &items {
        let plan = plan(&registry, std::slice::from_ref(&item.id)).expect("one item at a time");
        let what = match (plan.steps.first(), plan.left_out.first()) {
            (Some(step), _) => match &step.action {
                StepAction::Delete => format!("delete {} B", step.size.0),
                StepAction::RunTool {
                    command,
                    executable,
                    ..
                } => format!(
                    "run {} ({}) up to {} B",
                    command,
                    executable.display(),
                    step.size.0
                ),
            },
            (None, Some(left_out)) => format!("left out: {}", left_out.reason),
            (None, None) => "nothing".to_owned(),
        };
        println!(
            "{:<16} {}\n                 {what}",
            item.kind,
            item.path.display()
        );
    }
}
