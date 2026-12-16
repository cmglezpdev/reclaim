use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::{Backup, PlanStep, StepResult};

/// The file in the platform's data folder that keeps one JSON line per step.
pub(crate) const HISTORY_FILE: &str = "history.jsonl";

/// The record of every step Reclaim ran: what, when, how much and why.
pub(crate) struct History {
    file: File,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry<'a> {
    /// Seconds since 1970-01-01 UTC.
    at: u64,
    #[serde(flatten)]
    step: &'a PlanStep,
    result: &'a StepResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    backup: Option<&'a Backup>,
}

impl History {
    /// Opens the history in `dir` for appending, creating both if needed.
    pub(crate) fn open(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(HISTORY_FILE))?;
        Ok(Self { file })
    }

    pub(crate) fn record(
        &mut self,
        step: &PlanStep,
        result: &StepResult,
        backup: Option<&Backup>,
    ) -> io::Result<()> {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let mut line = serde_json::to_vec(&Entry {
            at,
            step,
            result,
            backup,
        })?;
        line.push(b'\n');
        self.file.write_all(&line)
    }
}
