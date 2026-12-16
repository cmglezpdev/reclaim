//! Searches this Mac's home folder for repos and projects and lists them,
//! with how long the search took. Touches nothing: git is only asked questions.
//!
//! Run with `cargo run --release -p reclaim-core --example discover`.

use std::time::Instant;

use reclaim_core::{FactValue, Registry};

fn main() {
    let registry = Registry::with_defaults().expect("failed to start the Reclaim engine");
    let started = Instant::now();
    let listed = registry.items().len();
    println!("{listed} items from providers in {:.2?}", started.elapsed());

    let started = Instant::now();
    registry.discover();
    let searched = started.elapsed();
    let items: Vec<_> = registry
        .items()
        .into_iter()
        .filter(|item| item.kind == "git-repo" || item.kind == "project")
        .collect();

    for item in &items {
        let facts: Vec<String> = item
            .facts
            .iter()
            .map(|fact| match &fact.value {
                FactValue::Text(text) => format!("{}: {text}", fact.label),
                FactValue::Bytes(bytes) => format!("{}: {} B", fact.label, bytes.0),
            })
            .collect();
        let nested = if item.parent.is_some() {
            " (nested)"
        } else {
            ""
        };
        println!(
            "{:<9} {}{nested}\n          {}",
            item.kind,
            item.path.display(),
            facts.join(" · ")
        );
    }
    let repos = items.iter().filter(|item| item.kind == "git-repo").count();
    println!(
        "{repos} repos and {} projects found in {searched:.2?}",
        items.len() - repos
    );
}
