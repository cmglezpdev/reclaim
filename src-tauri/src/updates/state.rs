use serde::Serialize;
use specta::Type;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub notes: Vec<NoteSection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NoteSection {
    pub title: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum UnsupportedReason {
    Development,
    ReadOnlyLocation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Retry {
    Check,
    Download { release: Release },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UpdateState {
    Unsupported {
        reason: UnsupportedReason,
    },
    Idle {
        checked_at: Option<u64>,
    },
    Checking,
    Available {
        release: Release,
    },
    Downloading {
        release: Release,
        received: u64,
        total: Option<u64>,
    },
    Waiting {
        release: Release,
    },
    Installing {
        release: Release,
    },
    Error {
        message: String,
        retry: Retry,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateEvent {
    Check,
    NotAvailable { checked_at: u64 },
    Available { release: Release },
    Install,
    Progress { received: u64, total: Option<u64> },
    Downloaded { busy: bool },
    CleanupFinished,
    Failed { message: String },
}

impl UpdateState {
    pub fn transition(&self, event: UpdateEvent) -> Option<UpdateState> {
        use UpdateEvent as Event;
        use UpdateState as State;

        let next = match (self, event) {
            (State::Unsupported { .. }, _) => return None,

            // A known release stays: a check from it, such as the one when
            // the window gains focus, would drop it, and lose it if it failed.
            (
                State::Idle { .. }
                | State::Error {
                    retry: Retry::Check,
                    ..
                },
                Event::Check,
            ) => State::Checking,
            (State::Checking, Event::NotAvailable { checked_at }) => State::Idle {
                checked_at: Some(checked_at),
            },
            (State::Checking, Event::Available { release }) => State::Available { release },

            (State::Available { release }, Event::Install)
            | (
                State::Error {
                    retry: Retry::Download { release },
                    ..
                },
                Event::Install,
            ) => State::Downloading {
                release: release.clone(),
                received: 0,
                total: None,
            },
            (State::Downloading { release, .. }, Event::Progress { received, total }) => {
                State::Downloading {
                    release: release.clone(),
                    received,
                    total,
                }
            }
            (State::Downloading { release, .. }, Event::Downloaded { busy }) => {
                let release = release.clone();
                if busy {
                    State::Waiting { release }
                } else {
                    State::Installing { release }
                }
            }
            (State::Waiting { release }, Event::CleanupFinished) => State::Installing {
                release: release.clone(),
            },

            (State::Checking, Event::Failed { message }) => State::Error {
                message,
                retry: Retry::Check,
            },
            (
                State::Downloading { release, .. } | State::Installing { release },
                Event::Failed { message },
            ) => State::Error {
                message,
                retry: Retry::Download {
                    release: release.clone(),
                },
            },

            _ => return None,
        };
        Some(next)
    }
}

pub fn parse_release_notes(text: &str) -> Vec<NoteSection> {
    let mut notes: Vec<NoteSection> = Vec::new();
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("### ") {
            notes.push(NoteSection {
                title: title.trim().to_owned(),
                items: Vec::new(),
            });
        } else if let (Some(item), Some(section)) = (line.strip_prefix("* "), notes.last_mut()) {
            section.items.push(item.trim().to_owned());
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> Release {
        Release {
            version: "0.2.0".to_owned(),
            notes: vec![],
        }
    }

    fn downloading() -> UpdateState {
        UpdateState::Downloading {
            release: release(),
            received: 0,
            total: None,
        }
    }

    fn failed() -> UpdateEvent {
        UpdateEvent::Failed {
            message: "Couldn't reach the update server.".to_owned(),
        }
    }

    fn run(state: UpdateState, events: Vec<UpdateEvent>) -> UpdateState {
        events.into_iter().fold(state, |state, event| {
            state.transition(event).unwrap_or(state)
        })
    }

    #[test]
    fn a_check_that_finds_a_release_offers_it() {
        let state = run(
            UpdateState::Idle { checked_at: None },
            vec![
                UpdateEvent::Check,
                UpdateEvent::Available { release: release() },
            ],
        );

        assert_eq!(state, UpdateState::Available { release: release() });
    }

    #[test]
    fn a_check_that_finds_nothing_records_when_it_ended() {
        let state = run(
            UpdateState::Idle { checked_at: None },
            vec![
                UpdateEvent::Check,
                UpdateEvent::NotAvailable { checked_at: 42 },
            ],
        );

        assert_eq!(
            state,
            UpdateState::Idle {
                checked_at: Some(42)
            }
        );
    }

    #[test]
    fn a_second_check_waits_for_the_first() {
        assert_eq!(UpdateState::Checking.transition(UpdateEvent::Check), None);
        assert_eq!(downloading().transition(UpdateEvent::Check), None);
    }

    #[test]
    fn a_check_keeps_a_release_already_found() {
        let available = UpdateState::Available { release: release() };
        let download_failed = run(downloading(), vec![failed()]);

        assert_eq!(available.transition(UpdateEvent::Check), None);
        assert_eq!(download_failed.transition(UpdateEvent::Check), None);
    }

    #[test]
    fn an_unsupported_copy_ignores_every_event() {
        let unsupported = UpdateState::Unsupported {
            reason: UnsupportedReason::Development,
        };

        for event in [
            UpdateEvent::Check,
            UpdateEvent::Install,
            UpdateEvent::NotAvailable { checked_at: 1 },
            UpdateEvent::Available { release: release() },
            failed(),
        ] {
            assert_eq!(unsupported.transition(event), None);
        }
    }

    #[test]
    fn installing_with_no_cleanup_downloads_then_installs() {
        let state = run(
            UpdateState::Available { release: release() },
            vec![
                UpdateEvent::Install,
                UpdateEvent::Progress {
                    received: 10,
                    total: Some(100),
                },
            ],
        );
        assert_eq!(
            state,
            UpdateState::Downloading {
                release: release(),
                received: 10,
                total: Some(100),
            }
        );

        let state = run(state, vec![UpdateEvent::Downloaded { busy: false }]);
        assert_eq!(state, UpdateState::Installing { release: release() });
    }

    #[test]
    fn a_running_cleanup_holds_the_restart_until_it_ends() {
        let state = run(
            UpdateState::Available { release: release() },
            vec![UpdateEvent::Install, UpdateEvent::Downloaded { busy: true }],
        );
        assert_eq!(state, UpdateState::Waiting { release: release() });

        let state = run(state, vec![UpdateEvent::CleanupFinished]);
        assert_eq!(state, UpdateState::Installing { release: release() });
    }

    #[test]
    fn a_failed_check_retries_the_check() {
        let state = run(UpdateState::Checking, vec![failed()]);

        assert_eq!(
            state,
            UpdateState::Error {
                message: "Couldn't reach the update server.".to_owned(),
                retry: Retry::Check,
            }
        );
        assert_eq!(
            state.transition(UpdateEvent::Check),
            Some(UpdateState::Checking)
        );
    }

    #[test]
    fn a_failed_download_or_install_retries_the_download() {
        for state in [
            downloading(),
            UpdateState::Installing { release: release() },
        ] {
            let state = run(state, vec![failed(), UpdateEvent::Install]);

            assert_eq!(state, downloading());
        }
    }

    #[test]
    fn install_needs_a_release() {
        assert_eq!(
            UpdateState::Idle { checked_at: None }.transition(UpdateEvent::Install),
            None
        );
        let check_failed = run(UpdateState::Checking, vec![failed()]);
        assert_eq!(check_failed.transition(UpdateEvent::Install), None);
    }

    #[test]
    fn late_events_from_an_earlier_step_change_nothing() {
        let installing = UpdateState::Installing { release: release() };

        for event in [
            UpdateEvent::Progress {
                received: 1,
                total: None,
            },
            UpdateEvent::Downloaded { busy: false },
            UpdateEvent::CleanupFinished,
            UpdateEvent::Available { release: release() },
        ] {
            assert_eq!(installing.transition(event), None);
        }
    }

    #[test]
    fn the_state_reaches_the_page_tagged_by_kind_in_camel_case() {
        let json = serde_json::to_value(UpdateState::Error {
            message: "Nope".to_owned(),
            retry: Retry::Download { release: release() },
        })
        .unwrap();

        assert_eq!(
            json,
            serde_json::json!({
                "kind": "error",
                "message": "Nope",
                "retry": { "kind": "download", "release": { "version": "0.2.0", "notes": [] } },
            })
        );
        assert_eq!(
            serde_json::to_value(UpdateState::Idle { checked_at: None }).unwrap(),
            serde_json::json!({ "kind": "idle", "checkedAt": null })
        );
    }

    #[test]
    fn release_notes_keep_headings_and_their_items() {
        let notes = parse_release_notes(
            "* before any heading\n\n### Features\n\n* clean caches\n* list worktrees \r\n\n### Bug Fixes\nplain text\n* stop the scan\n",
        );

        assert_eq!(
            notes,
            vec![
                NoteSection {
                    title: "Features".to_owned(),
                    items: vec!["clean caches".to_owned(), "list worktrees".to_owned()],
                },
                NoteSection {
                    title: "Bug Fixes".to_owned(),
                    items: vec!["stop the scan".to_owned()],
                },
            ]
        );
    }

    #[test]
    fn release_notes_without_headings_are_empty() {
        assert_eq!(parse_release_notes(""), vec![]);
        assert_eq!(parse_release_notes("Just text\n* item"), vec![]);
    }
}
