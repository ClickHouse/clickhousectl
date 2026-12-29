//! Error-message recovery hints when a saved project API key (`.clickhouse/credentials.json`)
//! fails or expires while shadowing an OAuth login.

use crate::cloud::client::{AuthSource, CloudClient, CloudError, CloudErrorKind};

/// Checks the saved OAuth tokens without refreshing; see [`refreshed_oauth_login_valid`].
pub(crate) fn oauth_login_valid() -> bool {
    matches!(
        crate::cloud::auth::load_tokens(),
        Ok(Some(tokens)) if crate::cloud::auth::is_token_valid(&tokens)
    )
}

/// Quietly refreshes OAuth tokens before checking validity: normal runs skip
/// OAuth refresh while a saved key outranks it. Storage/refresh errors are ignored.
pub(crate) async fn refreshed_oauth_login_valid() -> bool {
    let _ = crate::cloud::auth::ensure_fresh_tokens(true).await;
    oauth_login_valid()
}

pub(crate) fn credentials_path_display() -> String {
    crate::cloud::credentials::credentials_path()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| ".clickhouse/credentials.json".to_string())
}

pub(crate) fn recovery_lines(path: &str, granted: Option<&str>, oauth_valid: bool) -> Vec<String> {
    let mut key = format!("  Key: {path}");
    if let Some(roles) = granted {
        key.push_str(&format!(" (from `cloud access request`, {roles})"));
    }
    let oauth = if oauth_valid {
        "  OAuth login: valid (read-only)."
    } else {
        "  OAuth login: none valid."
    };
    let mut lines = vec![key, oauth.to_string()];
    if oauth_valid {
        lines.push(format!(
            "  New key: `clickhousectl cloud access plan --for \"<command>\"`, then `{}`",
            crate::cloud::grant::ACCESS_REQUEST
        ));
        lines.push(
            "  Or clear it to use the OAuth login: `clickhousectl cloud auth logout --api-keys`"
                .to_string(),
        );
    } else {
        lines.push(format!(
            "  First log in (needs the user): `clickhousectl cloud auth login`. Then: `{}`",
            crate::cloud::grant::ACCESS_REQUEST
        ));
    }
    lines
}

fn refusal_line(api_message: &str) -> String {
    let trimmed = api_message.trim();
    let message = trimmed.strip_suffix('.').unwrap_or(trimmed);
    let message = if message.is_empty() {
        "Unauthorized"
    } else {
        message
    };
    let reason = if message.contains("Key is not active") {
        "The saved API key for this project is expired or disabled"
    } else if message.contains("Key is not found") {
        "The saved API key for this project was deleted, or its id or secret is wrong"
    } else {
        "The API refused the saved API key for this project"
    };
    format!("{message}. {reason}, and it takes priority over the OAuth login here.")
}

pub(crate) fn unauthorized_message(
    api_message: &str,
    path: &str,
    granted: Option<&str>,
    oauth_valid: bool,
) -> String {
    let mut lines = vec![refusal_line(api_message)];
    lines.extend(recovery_lines(path, granted, oauth_valid));
    lines.join("\n")
}

/// Rewrites HTTP 401 errors from a saved credentials file with recovery hints,
/// refreshing OAuth only in that case and leaving all other errors unchanged.
pub(crate) async fn explain_unauthorized(client: &CloudClient, error: CloudError) -> CloudError {
    if !is_saved_key_401(client, &error) {
        return error;
    }
    let granted =
        crate::cloud::grant::active_grant(client.auth_source()).map(|grant| grant.roles_phrase());
    let oauth_valid = refreshed_oauth_login_valid().await;
    rewrite_unauthorized(error, granted.as_deref(), oauth_valid)
}

fn is_saved_key_401(client: &CloudClient, error: &CloudError) -> bool {
    client.auth_source() == AuthSource::CredentialsFile
        && error.kind == CloudErrorKind::Auth
        && error.failure.and_then(|failure| failure.http_status) == Some(401)
}

fn rewrite_unauthorized(error: CloudError, granted: Option<&str>, oauth_valid: bool) -> CloudError {
    let message = unauthorized_message(
        &error.message,
        &credentials_path_display(),
        granted,
        oauth_valid,
    );
    let details = error.details.map(|mut details| {
        details.message = message.clone();
        details
    });
    CloudError {
        message,
        details,
        ..error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "/home/dev/work/.clickhouse/credentials.json";

    #[test]
    fn recovery_lines_with_a_valid_oauth_login_offer_a_new_key_or_clearing_it() {
        let lines = recovery_lines(PATH, Some("role Service API Reader"), true);
        assert_eq!(
            lines,
            [
                "  Key: /home/dev/work/.clickhouse/credentials.json (from `cloud access request`, role Service API Reader)",
                "  OAuth login: valid (read-only).",
                "  New key: `clickhousectl cloud access plan --for \"<command>\"`, then `clickhousectl cloud access request --perms role:<UUID> --purpose \"<what, why; max 200 chars>\"`",
                "  Or clear it to use the OAuth login: `clickhousectl cloud auth logout --api-keys`",
            ]
        );
    }

    #[test]
    fn recovery_lines_without_a_valid_oauth_login_ask_for_a_login_first() {
        let lines = recovery_lines(PATH, None, false);
        assert_eq!(
            lines,
            [
                "  Key: /home/dev/work/.clickhouse/credentials.json",
                "  OAuth login: none valid.",
                "  First log in (needs the user): `clickhousectl cloud auth login`. Then: `clickhousectl cloud access request --perms role:<UUID> --purpose \"<what, why; max 200 chars>\"`",
            ]
        );
    }

    #[test]
    fn refusal_line_keeps_the_api_text_and_says_what_it_means_for_the_saved_key() {
        for (api, expected) in [
            (
                "UNAUTHORIZED: Key is not active",
                "UNAUTHORIZED: Key is not active. The saved API key for this project is expired or disabled, and it takes priority over the OAuth login here.",
            ),
            (
                "UNAUTHORIZED: Key is not found",
                "UNAUTHORIZED: Key is not found. The saved API key for this project was deleted, or its id or secret is wrong, and it takes priority over the OAuth login here.",
            ),
            (
                "Invalid credentials",
                "Invalid credentials. The API refused the saved API key for this project, and it takes priority over the OAuth login here.",
            ),
            (
                " UNAUTHORIZED: No Authorization header provided. ",
                "UNAUTHORIZED: No Authorization header provided. The API refused the saved API key for this project, and it takes priority over the OAuth login here.",
            ),
            (
                "UNAUTHORIZED: Key is not active.",
                "UNAUTHORIZED: Key is not active. The saved API key for this project is expired or disabled, and it takes priority over the OAuth login here.",
            ),
            (
                "",
                "Unauthorized. The API refused the saved API key for this project, and it takes priority over the OAuth login here.",
            ),
        ] {
            assert_eq!(refusal_line(api), expected, "{api:?}");
        }
    }

    #[test]
    fn unauthorized_message_leads_with_the_refusal_and_the_key_priority() {
        let message = unauthorized_message("UNAUTHORIZED: Key is not found", PATH, None, true);
        let lines: Vec<_> = message.lines().collect();
        assert_eq!(lines[0], refusal_line("UNAUTHORIZED: Key is not found"));
        assert_eq!(lines[1..], recovery_lines(PATH, None, true));
        let granted = unauthorized_message("Invalid credentials", PATH, Some("roles A, B"), false);
        assert!(
            granted.contains(
                "  Key: /home/dev/work/.clickhouse/credentials.json (from `cloud access request`, roles A, B)\n"
            ),
            "{granted}"
        );
        assert!(
            granted.contains("  OAuth login: none valid.\n"),
            "{granted}"
        );
    }

    #[tokio::test]
    async fn any_401_under_the_saved_key_is_rewritten() {
        use crate::failure::{ApiFailure, FailureKind};
        let refused = |status: u16, message: &str| {
            CloudError::auth(message)
                .with_failure(ApiFailure::with_status(FailureKind::Http4xx, status))
        };
        let flags = CloudClient::for_tests("http://localhost:1/v1", None);
        let kept = explain_unauthorized(&flags, refused(401, "Invalid credentials")).await;
        assert_eq!(kept.message, "Invalid credentials");
        let saved = CloudClient::for_tests_saved_key("http://localhost:1/v1");
        let other = explain_unauthorized(&saved, refused(403, "Invalid credentials")).await;
        assert_eq!(other.message, "Invalid credentials");
        // Call rewrite_unauthorized directly to avoid touching OAuth tokens in $HOME.
        for api in [
            "UNAUTHORIZED: Key is not active",
            "UNAUTHORIZED: Key is not found",
            "UNAUTHORIZED: something new",
            " Invalid credentials ",
            "Unauthorized",
        ] {
            assert!(is_saved_key_401(&saved, &refused(401, api)));
            let rewritten = rewrite_unauthorized(refused(401, api), None, false);
            let first = rewritten.message.lines().next().unwrap();
            assert_eq!(first, refusal_line(api), "{api:?}");
            assert!(first.starts_with(api.trim()), "{first}");
            assert_eq!(rewritten.kind, CloudErrorKind::Auth);
            assert_eq!(
                rewritten.failure.and_then(|failure| failure.http_status),
                Some(401)
            );
        }
    }
}
