use std::cmp::Reverse;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::FileExt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Backup, PlanStep, Registry, StepResult, Timestamp};

pub(crate) const HISTORY_FILE: &str = "history.jsonl";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub at: Timestamp,
    #[serde(flatten)]
    pub step: PlanStep,
    pub result: StepResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup: Option<Backup>,
}

pub(crate) struct History {
    file: File,
}

impl History {
    pub(crate) fn open(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(dir.join(HISTORY_FILE))?;
        // A write cut short, such as by a full disk, leaves a line with no
        // end. Ending it keeps the next clean's entry readable.
        let len = file.metadata()?.len();
        let mut last = [0u8];
        if len > 0 && file.read_at(&mut last, len - 1)? == 1 && last[0] != b'\n' {
            file.write_all(b"\n")?;
        }
        Ok(Self { file })
    }

    pub(crate) fn record(&mut self, entry: &HistoryEntry) -> io::Result<()> {
        let mut line = serde_json::to_vec(entry)?;
        line.push(b'\n');
        self.file.write_all(&line)
    }
}

pub fn history(registry: &Registry) -> Result<Vec<HistoryEntry>, String> {
    let bytes = match fs::read(registry.platform().data_dir().join(HISTORY_FILE)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Reclaim could not read its history: {error}")),
    };
    let mut entries: Vec<HistoryEntry> = bytes
        .split(|&byte| byte == b'\n')
        .rev()
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect();
    entries.sort_by_key(|entry| Reverse(entry.at));
    Ok(entries)
}
