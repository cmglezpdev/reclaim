//! One short line for each way an update can fail.
//!
//! The popover has room for a sentence, not for a URL, a chain of causes or
//! the plugin's advice to developers.

use tauri_plugin_updater::Error;

/// The longest message the popover shows, in characters.
const MAX_LENGTH: usize = 120;

/// What the popover says about `error`.
pub fn error_message(error: &Error) -> String {
    match error {
        // A stalled check or download ends with a read timeout.
        Error::Reqwest(error) if error.is_timeout() => {
            "The update server stopped answering.".to_owned()
        }
        Error::Reqwest(error) if error.is_connect() || error.is_request() || error.is_body() => {
            "Couldn't reach the update server.".to_owned()
        }
        // The plugin drops the status of a failed check, such as a 404, a 503
        // or a rate limit.
        Error::ReleaseNotFound => "The update server answered with an error.".to_owned(),
        // The plugin reports an HTTP error on the download only as text, such
        // as "Download request failed with status: 404 Not Found".
        Error::Network(message) => match status_code(message) {
            Some(status) => format!("The update server answered {status}."),
            None => first_line(message),
        },
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => "The update isn't signed by Reclaim.".to_owned(),
        other => first_line(&other.to_string()),
    }
}

/// The three-digit code after `status: `, if there is one.
fn status_code(message: &str) -> Option<u16> {
    let (_, rest) = message.split_once("status: ")?;
    rest.get(..3)?.parse().ok()
}

/// The first line of `message`, cut to [`MAX_LENGTH`] characters.
fn first_line(message: &str) -> String {
    let line = message.lines().next().unwrap_or_default().trim();
    if line.is_empty() {
        return "Something went wrong.".to_owned();
    }
    if line.chars().count() <= MAX_LENGTH {
        return line.to_owned();
    }
    let cut: String = line.chars().take(MAX_LENGTH - 1).collect();
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::net::TcpListener;
    use std::time::Duration;

    use super::*;

    /// Requests `url` with a 200 ms read timeout and returns the error.
    fn request_error(url: &str) -> Error {
        // The plugin installs the same provider before its first request.
        // The tests send only plain http, so its age does not matter.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let request = async {
            let client = reqwest::Client::builder()
                .read_timeout(Duration::from_millis(200))
                .build()
                .unwrap();
            client.get(url).send().await
        };
        let error = tauri::async_runtime::block_on(request).unwrap_err();
        Error::Reqwest(error)
    }

    #[test]
    fn a_server_that_refuses_the_connection_is_unreachable() {
        // Bind a free port, then close it, so nothing listens there.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();

        let error = request_error(&format!("http://127.0.0.1:{port}/latest.json"));

        assert_eq!(error_message(&error), "Couldn't reach the update server.");
    }

    #[test]
    fn a_server_that_never_answers_stopped_answering() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/latest.json", listener.local_addr().unwrap());
        // Accept the connection and read the request, but never reply.
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 1024];
            let _ = stream.read(&mut request);
            std::thread::sleep(Duration::from_secs(1));
        });

        let error = request_error(&url);

        assert_eq!(
            error_message(&error),
            "The update server stopped answering."
        );
        server.join().unwrap();
    }

    #[test]
    fn a_failed_download_names_the_status() {
        let error = Error::Network("Download request failed with status: 404 Not Found".to_owned());

        assert_eq!(error_message(&error), "The update server answered 404.");
    }

    #[test]
    fn a_feed_the_server_did_not_send_is_an_error() {
        assert_eq!(
            error_message(&Error::ReleaseNotFound),
            "The update server answered with an error."
        );
    }

    #[test]
    fn a_bad_signature_is_not_signed_by_reclaim() {
        let error = Error::SignedVersionMismatch {
            signed: "0.1.0".to_owned(),
            announced: "0.2.0".to_owned(),
        };

        assert_eq!(error_message(&error), "The update isn't signed by Reclaim.");
        assert_eq!(
            error_message(&Error::SignatureUtf8("x".to_owned())),
            "The update isn't signed by Reclaim."
        );
    }

    #[test]
    fn other_errors_keep_their_first_line() {
        let error = Error::Io(std::io::Error::other("disk full\nat /tmp/x"));

        assert_eq!(error_message(&error), "disk full");
    }

    #[test]
    fn a_long_message_is_cut() {
        let error = Error::Io(std::io::Error::other("a".repeat(300)));

        let message = error_message(&error);

        assert_eq!(message.chars().count(), MAX_LENGTH);
        assert!(message.ends_with('…'));
    }

    #[test]
    fn an_empty_message_still_says_something() {
        let error = Error::Io(std::io::Error::other(""));

        assert_eq!(error_message(&error), "Something went wrong.");
    }
}
