use crate::error::{Error, NetworkFailure, NetworkStage, Result};
use crate::version_manager::list::{
    Channel, VersionEntry, list_available_versions, list_installed_versions,
};
use crate::version_manager::network::{self, ProbeOutcome};
use crate::version_manager::platform::{DownloadSource, Platform, builds_probe_url};
use crate::version_manager::spec::VersionSpec;
use futures_util::{StreamExt, stream};
use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ResolvedVersion {
    pub source: DownloadSource,
    pub display_version: String,
    /// False for `builds.clickhouse.com`, where exact version is detected post-download.
    pub exact_version_known: bool,
    pub exact_version: Option<String>,
    pub channel: Option<Channel>,
}

/// Match `spec` locally without network access; floating specs (`Latest`, `Channel`)
/// always return `None`.
pub fn try_resolve_local(spec: &VersionSpec) -> Result<Option<String>> {
    match spec {
        VersionSpec::Latest | VersionSpec::Channel(_) => Ok(None),
        _ => {
            let installed = list_installed_versions()?;
            Ok(find_local_match(spec, &installed))
        }
    }
}

/// Expects `installed` sorted newest-first so `.find()` picks the highest match.
fn find_local_match(spec: &VersionSpec, installed: &[String]) -> Option<String> {
    match spec {
        VersionSpec::Latest | VersionSpec::Channel(_) => None,
        VersionSpec::Major(major) => {
            let prefix = format!("{}.", major);
            installed.iter().find(|v| v.starts_with(&prefix)).cloned()
        }
        VersionSpec::Minor(major, minor) => {
            let prefix = format!("{}.{}.", major, minor);
            installed.iter().find(|v| v.starts_with(&prefix)).cloned()
        }
        VersionSpec::Exact(version) => installed
            .iter()
            .find(|v| v.as_str() == version.as_str())
            .cloned(),
    }
}

pub async fn resolve(spec: &VersionSpec, platform: &Platform) -> Result<ResolvedVersion> {
    match spec {
        VersionSpec::Latest => resolve_latest(platform).await,
        VersionSpec::Channel(channel) => resolve_channel(*channel, platform).await,
        VersionSpec::Major(major) => resolve_major(*major, platform).await,
        VersionSpec::Minor(major, minor) => resolve_minor(*major, *minor, platform).await,
        VersionSpec::Exact(version) => resolve_exact(version, platform).await,
    }
}

async fn resolve_latest(_platform: &Platform) -> Result<ResolvedVersion> {
    Ok(ResolvedVersion {
        source: DownloadSource::Builds {
            version_path: "master".to_string(),
        },
        display_version: "latest".to_string(),
        exact_version_known: false,
        exact_version: None,
        channel: None,
    })
}

async fn resolve_channel(channel: Channel, platform: &Platform) -> Result<ResolvedVersion> {
    let available = list_available_versions().await?;
    let entry = available
        .iter()
        .find(|e| e.channel == channel)
        .ok_or_else(|| Error::NoMatchingVersion(channel.to_string()))?;

    let minor = extract_minor(&entry.version)?;

    if matches!(
        probe_builds(&minor, platform).await,
        ProbeOutcome::Available
    ) {
        return Ok(ResolvedVersion {
            source: DownloadSource::Builds {
                version_path: minor.clone(),
            },
            display_version: format!("{} ({})", minor, channel),
            exact_version_known: false,
            exact_version: None,
            channel: Some(channel),
        });
    }

    Ok(fallback_source(&entry.version, entry.channel, platform))
}

async fn resolve_major(major: u32, platform: &Platform) -> Result<ResolvedVersion> {
    // Probe all possible minors concurrently. The concurrency cap and outer
    // deadline prevent a major lookup from becoming 12 serial timeouts.
    let candidates = (1..=12)
        .rev()
        .map(|minor| {
            (
                minor,
                builds_probe_url(&format!("{}.{}", major, minor), platform),
            )
        })
        .collect::<Vec<_>>();
    let probe_summary = probe_candidates(
        candidates,
        network::RESOLUTION_OPERATION_TIMEOUT,
        NetworkStage::BuildProbe,
    )
    .await;

    // A failed candidate leaves the highest minor unknown, so do not silently
    // install a confirmed lower build from a partial probe set.
    if let Some(minor) = probe_summary.highest_available_if_complete() {
        let version_path = format!("{}.{}", major, minor);
        return Ok(ResolvedVersion {
            source: DownloadSource::Builds {
                version_path: version_path.clone(),
            },
            display_version: version_path,
            exact_version_known: false,
            exact_version: None,
            channel: None,
        });
    }

    let fallback = find_version_by_refs(&major.to_string())
        .await
        .map(|entry| fallback_source(&entry.version, entry.channel, platform));
    preserve_probe_failure(probe_summary.failure, fallback)
}

async fn resolve_minor(major: u32, minor: u32, platform: &Platform) -> Result<ResolvedVersion> {
    let version_path = format!("{}.{}", major, minor);
    let probe_url = builds_probe_url(&version_path, platform);
    let fallback_url = matching_refs_url(&version_path);
    resolve_minor_with_urls(&version_path, platform, &probe_url, &fallback_url).await
}

async fn resolve_minor_with_urls(
    version_path: &str,
    platform: &Platform,
    probe_url: &str,
    fallback_url: &str,
) -> Result<ResolvedVersion> {
    let probe_failure = match probe_url_once(probe_url).await {
        ProbeOutcome::Available => {
            return Ok(ResolvedVersion {
                source: DownloadSource::Builds {
                    version_path: version_path.to_string(),
                },
                display_version: version_path.to_string(),
                exact_version_known: false,
                exact_version: None,
                channel: None,
            });
        }
        ProbeOutcome::Missing => None,
        ProbeOutcome::Failed(failure) => Some(failure),
    };

    let fallback = find_version_by_refs_url(version_path, fallback_url)
        .await
        .map(|entry| fallback_source(&entry.version, entry.channel, platform));
    preserve_probe_failure(probe_failure, fallback)
}

fn preserve_probe_failure<T>(probe: Option<NetworkFailure>, fallback: Result<T>) -> Result<T> {
    match (probe, fallback) {
        (_, Ok(value)) => Ok(value),
        (Some(probe), Err(fallback)) => Err(Error::VersionResolutionFallback {
            probe,
            fallback: Box::new(fallback),
        }),
        (None, Err(fallback)) => Err(fallback),
    }
}

#[derive(Debug, Default)]
struct ProbeSummary {
    highest_available: Option<u32>,
    failure: Option<NetworkFailure>,
}

impl ProbeSummary {
    fn highest_available_if_complete(&self) -> Option<u32> {
        if self.failure.is_none() {
            self.highest_available
        } else {
            None
        }
    }
}

async fn probe_candidates(
    candidates: Vec<(u32, String)>,
    operation_timeout: Duration,
    stage: NetworkStage,
) -> ProbeSummary {
    let Some((_, first_url)) = candidates.first() else {
        return ProbeSummary::default();
    };
    let first_url = first_url.clone();
    let client = match network::client(network::METADATA_POLICY, stage, &first_url) {
        Ok(client) => client,
        Err(failure) => {
            return ProbeSummary {
                highest_available: None,
                failure: Some(failure),
            };
        }
    };
    let scan = stream::iter(candidates)
        .map(|(minor, url)| {
            let client = client.clone();
            async move {
                let outcome = network::probe(&client, &url, stage).await;
                (minor, outcome)
            }
        })
        .buffer_unordered(6)
        .collect::<Vec<_>>();
    let outcomes =
        match network::with_operation_timeout(operation_timeout, stage, &first_url, scan).await {
            Ok(outcomes) => outcomes,
            Err(failure) => {
                return ProbeSummary {
                    highest_available: None,
                    failure: Some(failure),
                };
            }
        };

    let mut summary = ProbeSummary::default();
    for (minor, outcome) in outcomes {
        match outcome {
            ProbeOutcome::Available => {
                summary.highest_available = Some(
                    summary
                        .highest_available
                        .map_or(minor, |current| current.max(minor)),
                );
            }
            ProbeOutcome::Missing => {}
            ProbeOutcome::Failed(failure) => {
                summary.failure = network::preferred_failure(summary.failure, failure);
            }
        }
    }
    summary
}

async fn probe_url_once(url: &str) -> ProbeOutcome {
    let client = match network::client(network::METADATA_POLICY, NetworkStage::BuildProbe, url) {
        Ok(client) => client,
        Err(failure) => return ProbeOutcome::Failed(failure),
    };
    network::probe(&client, url, NetworkStage::BuildProbe).await
}

async fn resolve_exact(version: &str, platform: &Platform) -> Result<ResolvedVersion> {
    // Fail fast if channel lookup fails: guessing `Stable` could build a wrong download URL.
    match find_exact_channel(version).await {
        Ok(channel) => Ok(fallback_source(version, channel, platform)),
        Err(Error::NoMatchingVersion(_)) => {
            let series = extract_minor(version)?;
            // The exact miss is definitive; fetching a retry hint is best-effort.
            let available = find_version_by_refs(&series).await.ok();

            Err(exact_version_no_match(version, &series, available.as_ref()))
        }
        Err(error) => Err(error),
    }
}

fn exact_version_no_match(version: &str, series: &str, available: Option<&VersionEntry>) -> Error {
    match available {
        Some(entry) => Error::ExactVersionUnavailable {
            version: version.to_string(),
            series: series.to_string(),
            available: entry.version.clone(),
        },
        None => Error::NoMatchingVersion(version.to_string()),
    }
}

async fn find_exact_channel(version: &str) -> Result<Channel> {
    let url = format!(
        "https://api.github.com/repos/ClickHouse/ClickHouse/git/matching-refs/tags/v{}-",
        version
    );
    let client = network::client(
        network::METADATA_POLICY,
        NetworkStage::VersionFallback,
        &url,
    )?;
    let response = network::send(client.get(&url), NetworkStage::VersionFallback, &url).await?;
    let response = network::ensure_success(response, NetworkStage::VersionFallback, &url)?;
    let refs: Vec<GitRef> = network::json(response, NetworkStage::VersionFallback, &url).await?;
    parse_exact_channel(&refs, version)
}

fn parse_exact_channel(refs: &[GitRef], version: &str) -> Result<Channel> {
    let version_prefix = format!("{}-", version);
    let mut exact_tag_found = false;

    for git_ref in refs {
        let Some(tag) = git_ref.ref_name.strip_prefix("refs/tags/v") else {
            continue;
        };
        if !tag.starts_with(&version_prefix) {
            continue;
        }
        exact_tag_found = true;

        if let Some(dash_pos) = tag.rfind('-') {
            let suffix = &tag[dash_pos + 1..];
            if let Some(channel) = Channel::from_tag_suffix(suffix) {
                return Ok(channel);
            }
        }
    }

    if exact_tag_found {
        Err(Error::UnknownVersionChannel(version.to_string()))
    } else {
        Err(Error::NoMatchingVersion(version.to_string()))
    }
}

fn fallback_source(version: &str, channel: Channel, platform: &Platform) -> ResolvedVersion {
    let source = if platform.packages_arch().is_some() {
        DownloadSource::Packages {
            channel,
            version: version.to_string(),
        }
    } else {
        DownloadSource::GitHub {
            version: version.to_string(),
            channel,
        }
    };

    ResolvedVersion {
        source,
        display_version: version.to_string(),
        exact_version_known: true,
        exact_version: Some(version.to_string()),
        channel: Some(channel),
    }
}

/// 403/404 means absent; transport, rate-limit, and 5xx errors stay classified
/// so fallback cannot mask them.
async fn probe_builds(version_path: &str, platform: &Platform) -> ProbeOutcome {
    let url = builds_probe_url(version_path, platform);
    probe_url_once(&url).await
}

#[derive(Deserialize)]
struct GitRef {
    #[serde(rename = "ref")]
    ref_name: String,
}

/// Uses GitHub's `matching-refs` endpoint so arbitrary historical versions
/// resolve in a single call.
async fn find_version_by_refs(prefix: &str) -> Result<VersionEntry> {
    let url = matching_refs_url(prefix);
    find_version_by_refs_url(prefix, &url).await
}

fn matching_refs_url(prefix: &str) -> String {
    format!(
        "https://api.github.com/repos/ClickHouse/ClickHouse/git/matching-refs/tags/v{}.",
        prefix
    )
}

async fn find_version_by_refs_url(prefix: &str, url: &str) -> Result<VersionEntry> {
    let client = network::client(network::METADATA_POLICY, NetworkStage::VersionFallback, url)?;
    let response = network::send(client.get(url), NetworkStage::VersionFallback, url).await?;
    let response = network::ensure_success(response, NetworkStage::VersionFallback, url)?;
    let refs: Vec<GitRef> = network::json(response, NetworkStage::VersionFallback, url).await?;
    parse_version_refs(&refs, prefix)
}

/// Prefers `stable`/`lts` tags, falling back to other suffixes (e.g. `-new`)
/// so newly tagged builds still resolve.
fn parse_version_refs(refs: &[GitRef], prefix: &str) -> Result<VersionEntry> {
    use super::list::compare_versions;
    use std::cmp::Ordering;

    let mut best: Option<VersionEntry> = None;
    let mut any: Option<VersionEntry> = None;
    for git_ref in refs {
        let Some(tag) = git_ref.ref_name.strip_prefix("refs/tags/v") else {
            continue;
        };
        if let Some(dash_pos) = tag.rfind('-') {
            let version = &tag[..dash_pos];
            let suffix = &tag[dash_pos + 1..];
            let is_higher = |current: &Option<VersionEntry>| match current {
                Some(existing) => compare_versions(version, &existing.version) == Ordering::Greater,
                None => true,
            };
            if let Some(channel) = Channel::from_tag_suffix(suffix) {
                if is_higher(&best) {
                    best = Some(VersionEntry {
                        version: version.to_string(),
                        channel,
                    });
                }
            } else if is_higher(&any) {
                any = Some(VersionEntry {
                    version: version.to_string(),
                    channel: Channel::Stable,
                });
            }
        }
    }

    best.or(any)
        .ok_or_else(|| Error::NoMatchingVersion(prefix.to_string()))
}

fn extract_minor(version: &str) -> Result<String> {
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() >= 2 {
        Ok(format!("{}.{}", parts[0], parts[1]))
    } else {
        Err(Error::NoMatchingVersion(format!(
            "cannot extract minor version from '{}'",
            version
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::NetworkCategory;
    use crate::version_manager::platform::Os;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn make_ref(name: &str) -> GitRef {
        GitRef {
            ref_name: name.to_string(),
        }
    }

    async fn mount_status(server: &MockServer, endpoint: &str, method_name: &str, status: u16) {
        Mock::given(method(method_name))
            .and(path(endpoint))
            .respond_with(ResponseTemplate::new(status))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn build_probe_distinguishes_misses_rate_limits_and_server_errors() {
        let cases = [
            (403, None),
            (404, None),
            (429, Some(NetworkCategory::RateLimited)),
            (500, Some(NetworkCategory::ServerError)),
        ];
        for (status, category) in cases {
            let server = MockServer::start().await;
            mount_status(&server, "/probe", "HEAD", status).await;

            let outcome = probe_url_once(&format!("{}/probe", server.uri())).await;

            match (outcome, category) {
                (ProbeOutcome::Missing, None) => {}
                (ProbeOutcome::Failed(failure), Some(expected)) => {
                    assert_eq!(failure.stage, NetworkStage::BuildProbe);
                    assert_eq!(failure.category, expected);
                }
                (outcome, expected) => panic!("unexpected outcome {outcome:?} for {expected:?}"),
            }
        }
    }

    #[tokio::test]
    async fn forbidden_and_not_found_probes_use_the_release_fallback() {
        let platform = Platform {
            os: Os::Linux,
            arch: crate::version_manager::platform::Arch::X86_64,
        };
        for status in [403, 404] {
            let server = MockServer::start().await;
            mount_status(&server, "/probe", "HEAD", status).await;
            Mock::given(method("GET"))
                .and(path("/refs"))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                    {"ref": "refs/tags/v25.12.9.61-stable"}
                ])))
                .mount(&server)
                .await;

            let resolved = resolve_minor_with_urls(
                "25.12",
                &platform,
                &format!("{}/probe", server.uri()),
                &format!("{}/refs", server.uri()),
            )
            .await
            .unwrap();

            assert!(matches!(resolved.source, DownloadSource::Packages { .. }));
            assert_eq!(resolved.exact_version.as_deref(), Some("25.12.9.61"));
        }
    }

    #[tokio::test]
    async fn failed_fallback_keeps_the_original_rate_limit_failure_primary() {
        let server = MockServer::start().await;
        mount_status(&server, "/probe", "HEAD", 429).await;
        mount_status(&server, "/refs", "GET", 500).await;
        let platform = Platform {
            os: Os::Linux,
            arch: crate::version_manager::platform::Arch::X86_64,
        };

        let error = resolve_minor_with_urls(
            "25.12",
            &platform,
            &format!("{}/probe?probe_token=secret", server.uri()),
            &format!("{}/refs?fallback_token=secret", server.uri()),
        )
        .await
        .unwrap_err();

        let message = error.to_string();
        let Error::VersionResolutionFallback { probe, fallback } = error else {
            panic!("expected probe and fallback failure, got {message}");
        };
        assert_eq!(probe.category, NetworkCategory::RateLimited);
        assert!(matches!(
            *fallback,
            Error::Network(NetworkFailure {
                category: NetworkCategory::ServerError,
                ..
            })
        ));
        let probe_at = message.find("rate-limited").expect(&message);
        let fallback_at = message.find("server-error").expect(&message);
        assert!(probe_at < fallback_at, "{message}");
        assert!(!message.contains("secret"), "{message}");
    }

    #[tokio::test]
    async fn no_match_fallback_does_not_replace_a_server_probe_failure() {
        let server = MockServer::start().await;
        mount_status(&server, "/probe", "HEAD", 500).await;
        Mock::given(method("GET"))
            .and(path("/refs"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
            .mount(&server)
            .await;
        let platform = Platform {
            os: Os::Linux,
            arch: crate::version_manager::platform::Arch::X86_64,
        };

        let error = resolve_minor_with_urls(
            "25.12",
            &platform,
            &format!("{}/probe", server.uri()),
            &format!("{}/refs", server.uri()),
        )
        .await
        .unwrap_err();

        let Error::VersionResolutionFallback { probe, fallback } = error else {
            panic!("expected probe and fallback failure");
        };
        assert_eq!(probe.category, NetworkCategory::ServerError);
        assert!(matches!(*fallback, Error::NoMatchingVersion(_)));
    }

    // Paused clock keeps the deadline deterministic under load.
    #[tokio::test(start_paused = true)]
    async fn candidate_probe_set_has_one_bounded_operation_deadline() {
        let server = MockServer::start().await;
        Mock::given(method("HEAD"))
            .and(path("/probe"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_millis(500)))
            .mount(&server)
            .await;
        let candidates = (1..=12)
            .map(|minor| (minor, format!("{}/probe", server.uri())))
            .collect();
        let started = tokio::time::Instant::now();

        let summary = probe_candidates(
            candidates,
            Duration::from_millis(60),
            NetworkStage::BuildProbe,
        )
        .await;

        assert!(started.elapsed() < Duration::from_millis(250));
        assert_eq!(summary.highest_available, None);
        assert_eq!(summary.failure.unwrap().category, NetworkCategory::Timeout);
    }

    #[test]
    fn major_resolution_discards_partial_probe_results() {
        let summary = ProbeSummary {
            highest_available: Some(11),
            failure: Some(NetworkFailure::new(
                NetworkStage::BuildProbe,
                "https://builds.example.test/25.12/clickhouse",
                NetworkCategory::ServerError,
            )),
        };

        assert_eq!(summary.highest_available_if_complete(), None);
    }

    #[test]
    fn extract_minor_keeps_major_and_minor_or_rejects_a_bare_major() {
        for (version, expected) in [
            ("25.12.9.61", "25.12"),
            ("24.8.6.70", "24.8"),
            ("25.12", "25.12"),
        ] {
            assert_eq!(extract_minor(version).unwrap(), expected, "{version}");
        }
        assert!(extract_minor("25").is_err());
    }

    #[test]
    fn fallback_source_uses_packages_on_linux_and_github_on_macos() {
        use crate::version_manager::platform::Arch;
        for (platform, expected) in [
            (
                Platform {
                    os: Os::Linux,
                    arch: Arch::X86_64,
                },
                DownloadSource::Packages {
                    channel: Channel::Stable,
                    version: "25.12.9.61".to_string(),
                },
            ),
            (
                Platform {
                    os: Os::MacOS,
                    arch: Arch::Aarch64,
                },
                DownloadSource::GitHub {
                    version: "25.12.9.61".to_string(),
                    channel: Channel::Stable,
                },
            ),
        ] {
            let resolved = fallback_source("25.12.9.61", Channel::Stable, &platform);
            assert_eq!(resolved.source, expected, "{platform:?}");
            assert_eq!(resolved.exact_version.as_deref(), Some("25.12.9.61"));
            assert!(resolved.exact_version_known);
            assert_eq!(resolved.channel, Some(Channel::Stable));
        }
    }

    #[test]
    fn parse_version_refs_prefers_the_highest_known_channel_then_any_tagged_build() {
        type RefsCase = (
            &'static [&'static str],
            &'static str,
            Option<(&'static str, Channel)>,
        );
        let cases: &[RefsCase] = &[
            (
                &["refs/tags/v25.12.9.61-stable"],
                "25.12",
                Some(("25.12.9.61", Channel::Stable)),
            ),
            (
                &["refs/tags/v24.8.10.6-lts"],
                "24.8",
                Some(("24.8.10.6", Channel::Lts)),
            ),
            (
                &["refs/tags/v26.4.1.1-new", "refs/tags/v26.4.2.5-stable"],
                "26.4",
                Some(("26.4.2.5", Channel::Stable)),
            ),
            (
                &["refs/tags/v26.4.2.5-stable", "refs/tags/v26.4.3.1-beta"],
                "26.4",
                Some(("26.4.2.5", Channel::Stable)),
            ),
            (
                &["refs/tags/v26.4.1.1-new"],
                "26.4",
                Some(("26.4.1.1", Channel::Stable)),
            ),
            (
                &[
                    "refs/tags/v25.12.1.10-stable",
                    "refs/tags/v25.12.9.61-stable",
                ],
                "25.12",
                Some(("25.12.9.61", Channel::Stable)),
            ),
            (
                &[
                    "refs/tags/v25.12.10.5-stable",
                    "refs/tags/v25.12.9.61-stable",
                ],
                "25.12",
                Some(("25.12.10.5", Channel::Stable)),
            ),
            (&[], "99.99", None),
            (&["refs/heads/main", "something/else"], "25.12", None),
            (&["refs/tags/v25.12.9.61"], "25.12", None),
        ];
        for (names, prefix, expected) in cases {
            let refs: Vec<GitRef> = names.iter().map(|name| make_ref(name)).collect();
            match (parse_version_refs(&refs, prefix), expected) {
                (Ok(entry), Some((version, channel))) => {
                    assert_eq!(entry.version, *version, "{names:?}");
                    assert_eq!(entry.channel, *channel, "{names:?}");
                }
                (Err(Error::NoMatchingVersion(missing)), None) => {
                    assert_eq!(missing, *prefix, "{names:?}");
                }
                (Ok(entry), None) => panic!("{names:?}: unexpected {}", entry.version),
                (Err(error), _) => panic!("{names:?}: unexpected {error:?}"),
            }
        }
    }

    #[test]
    fn parse_exact_channel_needs_a_known_suffix_on_the_exact_tag() {
        for (name, version, expected) in [
            (
                Some("refs/tags/v25.12.9.61-stable"),
                "25.12.9.61",
                Some(Channel::Stable),
            ),
            (
                Some("refs/tags/v24.8.10.6-lts"),
                "24.8.10.6",
                Some(Channel::Lts),
            ),
            (Some("refs/tags/v26.4.1.1-new"), "26.4.1.1", None),
        ] {
            let refs: Vec<GitRef> = name.into_iter().map(make_ref).collect();
            match (parse_exact_channel(&refs, version), expected) {
                (Ok(channel), Some(expected)) => assert_eq!(channel, expected, "{version}"),
                (Err(Error::UnknownVersionChannel(unknown)), None) => {
                    assert_eq!(unknown, version)
                }
                (result, _) => panic!("{version}: unexpected {result:?}"),
            }
        }

        let error = parse_exact_channel(&[], "25.12.9.61").unwrap_err();
        assert!(matches!(
            error,
            Error::NoMatchingVersion(ref version) if version == "25.12.9.61"
        ));
    }

    #[test]
    fn exact_version_no_match_hints_the_highest_series_version_when_one_exists() {
        let refs = vec![
            make_ref("refs/tags/v26.2.19.43-stable"),
            make_ref("refs/tags/v26.2.9.9-stable"),
            make_ref("refs/tags/v26.2.20.4-stable"),
        ];
        let available = parse_version_refs(&refs, "26.2").unwrap();

        let error = exact_version_no_match("26.2.8.7", "26.2", Some(&available));

        assert!(matches!(
            error,
            Error::ExactVersionUnavailable {
                ref version,
                ref series,
                ref available,
            } if version == "26.2.8.7"
                && series == "26.2"
                && available == "26.2.20.4"
        ));

        let error = exact_version_no_match("99.99.1.1", "99.99", None);

        assert!(matches!(
            error,
            Error::NoMatchingVersion(ref version) if version == "99.99.1.1"
        ));
    }

    #[test]
    fn find_local_match_takes_the_first_installed_version_on_component_boundaries() {
        let exact = || VersionSpec::Exact("25.12.9.61".to_string());
        let cases: [(VersionSpec, &[&str], Option<&str>); 11] = [
            (VersionSpec::Latest, &["25.12.9.61"], None),
            (VersionSpec::Channel(Channel::Stable), &["25.12.9.61"], None),
            (VersionSpec::Channel(Channel::Lts), &["25.12.9.61"], None),
            (
                VersionSpec::Major(25),
                &["25.12.9.61", "24.8.6.70"],
                Some("25.12.9.61"),
            ),
            (
                VersionSpec::Major(25),
                &["25.12.9.61", "25.5.2.1"],
                Some("25.12.9.61"),
            ),
            (VersionSpec::Major(25), &["250.1.2.3"], None),
            (VersionSpec::Major(25), &["24.12.9.61"], None),
            (
                VersionSpec::Minor(25, 12),
                &["25.120.1.1", "25.12.9.61"],
                Some("25.12.9.61"),
            ),
            (VersionSpec::Minor(25, 12), &["25.11.9.61"], None),
            (exact(), &["25.12.9.61"], Some("25.12.9.61")),
            (exact(), &["25.12.9.6", "25.12.9.611"], None),
        ];
        for (spec, installed, expected) in cases {
            let installed: Vec<String> = installed.iter().map(|v| v.to_string()).collect();
            assert_eq!(
                find_local_match(&spec, &installed).as_deref(),
                expected,
                "{spec:?} in {installed:?}"
            );
        }
    }
}
