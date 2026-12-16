//! Page selection and output shared by the cursor-paginated list commands.

use crate::cloud::client::{CloudClient, Result as CloudResult};
use clap::Args;
use clickhouse_cloud_api::models::ApiResponse;
use std::borrow::Cow;

/// `--limit`, `--cursor` and `--all` for a list command that returns one page by default.
#[derive(Args, Debug, Clone, Default, PartialEq, Eq)]
pub struct PageArgs {
    /// Maximum records per page, at least 1; omit for the server default
    #[arg(long, allow_negative_numbers = true, value_parser = parse_page_limit)]
    pub limit: Option<i64>,

    /// Opaque continuation token from nextCursor; conflicts with --all
    #[arg(long, allow_hyphen_values = true, conflicts_with = "all")]
    pub cursor: Option<String>,

    /// Fetch every page; --limit sets the size of each page
    #[arg(long, conflicts_with = "cursor")]
    pub all: bool,
}

/// Accepts any page size of at least 1; the server owns the upper bound.
pub(super) fn parse_page_limit(value: &str) -> Result<i64, String> {
    let limit: i64 = value
        .parse()
        .map_err(|_| format!("`{value}` is not a whole number"))?;
    if limit < 1 {
        return Err("must be at least 1".to_string());
    }
    Ok(limit)
}

/// One page of a list, or every page combined when the metadata is absent.
#[derive(serde::Serialize, Debug, PartialEq)]
pub(super) struct Page<T> {
    pub(super) result: Vec<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) limit: Option<i64>,
    #[serde(rename = "totalCount", skip_serializing_if = "Option::is_none")]
    pub(super) total_count: Option<i64>,
    #[serde(rename = "nextCursor", skip_serializing_if = "Option::is_none")]
    pub(super) next_cursor: Option<String>,
}

impl<T> Page<T> {
    /// One page with the envelope's metadata; fails when the response has no `result`.
    pub(super) fn from_response(mut response: ApiResponse<Vec<T>>) -> CloudResult<Self> {
        let limit = response.limit;
        let total_count = response.total_count;
        let next_cursor = response.next_cursor.take();
        Ok(Self {
            result: CloudClient::unwrap_response(response)?,
            limit,
            total_count,
            next_cursor,
        })
    }

    /// Every page combined; serializes as `{"result": [...]}` with no cursor.
    pub(super) fn all(result: Vec<T>) -> Self {
        Self {
            result,
            limit: None,
            total_count: None,
            next_cursor: None,
        }
    }
}

/// Shell-quote a value for a command the user may paste; `None` for control characters.
pub(super) fn quote_shell_argument_for_display(value: &str) -> Option<Cow<'_, str>> {
    // Control characters are unsafe to paste into an interactive shell, even when quoted.
    if value.chars().any(char::is_control) {
        return None;
    }
    shlex::try_quote(value).ok()
}

/// The full command that reads the next page of a list, or `None` when a value
/// cannot be shown safely.
///
/// It is rebuilt from `subcommand` (the words after `clickhousectl cloud`) and
/// the resolved `scope` flags rather than appended to the user's arguments, so a
/// flag the user already passed is never repeated.
fn next_page_command(
    subcommand: &[&str],
    scope: &[(&str, &str)],
    limit: Option<i64>,
    cursor: &str,
) -> Option<String> {
    let mut words = vec!["clickhousectl".to_string(), "cloud".to_string()];
    words.extend(subcommand.iter().map(|word| word.to_string()));
    // Equals signs keep values beginning with '-' attached to their flags.
    for (flag, value) in scope {
        words.push(format!(
            "{flag}={}",
            quote_shell_argument_for_display(value)?
        ));
    }
    if let Some(limit) = limit {
        words.push(format!("--limit={limit}"));
    }
    words.push(format!(
        "--cursor={}",
        quote_shell_argument_for_display(cursor)?
    ));
    Some(words.join(" "))
}

/// Tell a human how to read the next page: `subcommand` is the list command after
/// `clickhousectl cloud` and `scope` the flags that select what it lists, with
/// resolved values (such as `[("--org", org_id)]`; empty for unscoped lists).
pub(super) fn print_continuation_hint(
    plural_noun: &str,
    subcommand: &[&str],
    scope: &[(&str, &str)],
    limit: Option<i64>,
    next_cursor: Option<&str>,
) {
    let Some(cursor) = next_cursor else {
        return;
    };
    match next_page_command(subcommand, scope, limit, cursor) {
        Some(command) => {
            println!("More {plural_noun} are available. Run `{command}` to continue, or use --all.")
        }
        None => println!(
            "More {plural_noun} are available. Use --json to read nextCursor and pass it with --cursor, or use --all."
        ),
    }
}

/// The empty state of a list: the whole list when `--all` was passed or the
/// one page read is both the first and the last, otherwise only this page.
pub(super) fn print_empty(plural_noun: &str, page: &PageArgs, next_cursor: Option<&str>) {
    if page.all || (page.cursor.is_none() && next_cursor.is_none()) {
        println!("No {plural_noun} found");
    } else {
        println!("No {plural_noun} found on this page");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::cloud::cli::CloudCommands;
    use crate::cloud::organizations::OrgCommands;
    use clap::Parser;
    use clap::error::ErrorKind;

    fn parse_org_list(flags: &[&str]) -> Result<PageArgs, clap::Error> {
        let mut args = vec!["clickhousectl", "cloud", "org", "list"];
        args.extend_from_slice(flags);
        let cli = Cli::try_parse_from(args)?;
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud")
        };
        let CloudCommands::Org {
            command: OrgCommands::List(page),
        } = cloud.command
        else {
            panic!("expected org list")
        };
        Ok(page)
    }

    #[test]
    fn page_args_default_to_one_server_sized_page() {
        assert_eq!(parse_org_list(&[]).unwrap(), PageArgs::default());
    }

    #[test]
    fn page_args_accept_any_limit_from_one_and_opaque_cursors() {
        for size in ["1", "101", "100000", "9223372036854775807"] {
            for token in ["", "-opaque +/=&?雪", "--looks-like-a-flag"] {
                let page = parse_org_list(&["--limit", size, "--cursor", token]).unwrap();
                assert_eq!(page.limit, Some(size.parse().unwrap()));
                assert_eq!(page.cursor.as_deref(), Some(token));
                assert!(!page.all);
            }
            let page = parse_org_list(&["--all", "--limit", size]).unwrap();
            assert_eq!(page.limit, Some(size.parse().unwrap()));
            assert!(page.all);
        }
    }

    #[test]
    fn page_args_reject_a_limit_below_one_as_a_value_error() {
        for flags in [
            vec!["--limit", "0"],
            vec!["--limit", "-1"],
            vec!["--limit=-1"],
            vec!["--limit", "-9223372036854775808"],
            vec!["--limit", "x"],
            vec!["--limit", "9223372036854775808"],
        ] {
            let error = parse_org_list(&flags).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::ValueValidation, "{flags:?}");
            assert!(error.to_string().contains("--limit"), "{flags:?}");
        }
    }

    #[test]
    fn page_args_cursor_conflicts_with_all() {
        for flags in [
            vec!["--cursor", "x", "--all"],
            vec!["--all", "--cursor", "-x"],
        ] {
            assert_eq!(
                parse_org_list(&flags).unwrap_err().kind(),
                ErrorKind::ArgumentConflict,
                "{flags:?}"
            );
        }
    }

    /// The flatten is wired on every command that takes `PageArgs`.
    #[test]
    fn role_and_snapshot_lists_take_the_page_flags() {
        let cli = Cli::try_parse_from(["chctl", "cloud", "org", "role", "list", "--all"]).unwrap();
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud")
        };
        assert!(matches!(
            cloud.command,
            CloudCommands::Org {
                command: OrgCommands::Role {
                    command: crate::cloud::organizations::RoleCommands::List(PageArgs {
                        all: true,
                        ..
                    })
                }
            }
        ));
        let cli = Cli::try_parse_from([
            "chctl",
            "cloud",
            "clickhouse",
            "snapshot",
            "list",
            "--clickhouse",
            "svc",
            "--limit",
            "2",
            "--cursor",
            "-c",
        ])
        .unwrap();
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud")
        };
        let CloudCommands::Service {
            command:
                crate::cloud::services::ServiceCommands::Snapshot {
                    command: crate::cloud::backups::SnapshotCommands::List { page, .. },
                },
        } = cloud.command
        else {
            panic!("expected snapshot list")
        };
        assert_eq!(
            page,
            PageArgs {
                limit: Some(2),
                cursor: Some("-c".to_string()),
                all: false
            }
        );
        for args in [
            vec!["org", "role", "list", "--limit", "0"],
            vec![
                "clickhouse",
                "snapshot",
                "list",
                "--clickhouse",
                "svc",
                "--limit=-1",
            ],
        ] {
            let mut full = vec!["chctl", "cloud"];
            full.extend(args);
            assert_eq!(
                Cli::try_parse_from(full).err().unwrap().kind(),
                ErrorKind::ValueValidation
            );
        }
    }

    #[test]
    fn page_from_response_keeps_metadata_and_requires_a_result() {
        let page = Page::from_response(ApiResponse {
            result: Some(vec![1]),
            limit: Some(2),
            total_count: Some(3),
            next_cursor: Some(String::new()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            serde_json::to_value(&page).unwrap(),
            serde_json::json!({"result": [1], "limit": 2, "totalCount": 3, "nextCursor": ""})
        );
        let sparse = Page::from_response(ApiResponse {
            result: Some(Vec::<i32>::new()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            serde_json::to_value(&sparse).unwrap(),
            serde_json::json!({"result": []})
        );
        assert!(Page::<i32>::from_response(ApiResponse::default()).is_err());
    }

    #[test]
    fn combined_pages_serialize_as_a_result_object() {
        assert_eq!(
            serde_json::to_value(Page::all(vec!["a", "b"])).unwrap(),
            serde_json::json!({"result": ["a", "b"]})
        );
    }

    /// The continuation hint is pasted into a shell: quoted tokens must split
    /// back to exactly the cursor, and control characters are never printed.
    #[test]
    fn quote_shell_argument_for_display_round_trips_or_refuses_control_characters() {
        for cursor in [
            "",
            "plain-token",
            "-leading-hyphen",
            "-opaque +/=&?'雪",
            "$(printf injected); `printf injected`",
            "{one,two}\u{a0}three",
            "\"double\" \\backslash",
        ] {
            let quoted = quote_shell_argument_for_display(cursor).expect("printable cursor");
            assert_eq!(
                shlex::split(&format!("--cursor={quoted}")),
                Some(vec![format!("--cursor={cursor}")]),
                "{cursor:?} quoted as {quoted}"
            );
        }
        for cursor in ["nul\0byte", "tab\there", "return\rhere", "\n\u{1b}[31m"] {
            assert!(
                quote_shell_argument_for_display(cursor).is_none(),
                "{cursor:?}"
            );
        }
    }

    /// What a printed next-page command selects once a shell splits it and clap parses it:
    /// the `--org`, the `--clickhouse` (snapshot list only) and the page flags.
    fn parse_next_page_command(command: &str) -> (Option<String>, Option<String>, PageArgs) {
        let words = shlex::split(command).unwrap_or_else(|| panic!("does not split: {command}"));
        let cli = Cli::try_parse_from(&words).unwrap_or_else(|error| panic!("{command}: {error}"));
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud: {command}")
        };
        let (clickhouse, page) = match cloud.command {
            CloudCommands::Org {
                command: OrgCommands::List(page),
            }
            | CloudCommands::Org {
                command:
                    OrgCommands::Role {
                        command: crate::cloud::organizations::RoleCommands::List(page),
                    },
            } => (None, page),
            CloudCommands::Service {
                command:
                    crate::cloud::services::ServiceCommands::Snapshot {
                        command: crate::cloud::backups::SnapshotCommands::List { service, page },
                    },
            } => (service.clickhouse, page),
            _ => panic!("expected a paged list: {command}"),
        };
        (cloud.org, clickhouse, page)
    }

    #[test]
    fn next_page_command_parses_back_to_the_same_list_scope_and_page_size() {
        let org = "-org 1";
        let service = "svc 'b'";
        let cursor = "-next page";
        for (subcommand, scope, expected_org, expected_clickhouse) in [
            (&["org", "list"][..], &[][..], None, None),
            (
                &["org", "role", "list"][..],
                &[("--org", org)][..],
                Some(org),
                None,
            ),
            (
                &["clickhouse", "snapshot", "list"][..],
                &[("--clickhouse", service), ("--org", org)][..],
                Some(org),
                Some(service),
            ),
        ] {
            for limit in [None, Some(5)] {
                let command = next_page_command(subcommand, scope, limit, cursor).unwrap();
                assert_eq!(
                    parse_next_page_command(&command),
                    (
                        expected_org.map(str::to_string),
                        expected_clickhouse.map(str::to_string),
                        PageArgs {
                            limit,
                            cursor: Some(cursor.to_string()),
                            all: false,
                        }
                    ),
                    "{command}"
                );
            }
        }
    }

    #[test]
    fn next_page_command_refuses_values_unsafe_to_paste() {
        assert_eq!(next_page_command(&["org", "list"], &[], None, "a\nb"), None);
        assert_eq!(
            next_page_command(&["org", "role", "list"], &[("--org", "o\u{1b}")], None, "c"),
            None
        );
    }
}
