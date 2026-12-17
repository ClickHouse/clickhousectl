use clickhouse_cloud_api::models::*;
use clickhouse_cloud_api::{Client, Error};
use wiremock::matchers::{basic_auth, body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::{ok_json, setup};

// ===========================================================================
// Claimable organization
// ===========================================================================

#[tokio::test]
async fn claimable_organization_create_posts_an_empty_body_without_auth() {
    let s = MockServer::start().await;
    let c = Client::with_base_url(s.uri(), "", "");

    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .and(body_json(serde_json::json!({})))
        .respond_with(ok_json(serde_json::json!({
            "organizationId": "4f1d2c3b-5a6e-4f70-8a9b-0c1d2e3f4a5b",
            "apiKey": { "keyId": "key-1", "keySecret": "secret-1" },
            "expiresAt": "2026-11-25T12:00:00Z",
            "limits": {
                "creditUsd": 25,
                "tier": "BASIC",
                "clickHouseServices": 1,
                "postgresServices": 1,
                "clickHouseMemoryGb": 8
            }
        })))
        .expect(1)
        .mount(&s)
        .await;

    let org = c
        .claimable_organization_create(&ClaimableOrganizationPostRequest::default())
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(
        org.organization_id.as_deref(),
        Some("4f1d2c3b-5a6e-4f70-8a9b-0c1d2e3f4a5b")
    );
    let key = org.api_key.unwrap();
    assert_eq!(key.key_id.as_deref(), Some("key-1"));
    assert_eq!(key.key_secret.as_deref(), Some("secret-1"));
    assert_eq!(
        org.expires_at,
        Some("2026-11-25T12:00:00Z".parse().unwrap())
    );
    assert_eq!(
        org.limits,
        Some(serde_json::json!({
            "creditUsd": 25,
            "tier": "BASIC",
            "clickHouseServices": 1,
            "postgresServices": 1,
            "clickHouseMemoryGb": 8
        }))
    );

    let requests = s.received_requests().await.unwrap();
    assert!(!requests[0].headers.contains_key("authorization"));
}

#[tokio::test]
async fn claimable_organization_create_sends_the_proof_of_work() {
    let s = MockServer::start().await;
    let c = Client::with_base_url(s.uri(), "", "");

    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .and(body_json(serde_json::json!({
            "proofOfWork": {
                "algorithm": "vdf-wesolowski-rsa2048-v1",
                "challenge": "token-1",
                "y": "aa",
                "pi": "bb"
            }
        })))
        .respond_with(ok_json(serde_json::json!({ "organizationId": "org-1" })))
        .expect(1)
        .mount(&s)
        .await;

    let request = ClaimableOrganizationPostRequest {
        proof_of_work: Some(ClaimableProofOfWork::ClaimableVdfProofOfWork(
            ClaimableVdfProofOfWork {
                algorithm: ClaimableVdfProofOfWorkAlgorithm::VdfWesolowskiRsa2048V1,
                challenge: "token-1".to_string(),
                y: "aa".to_string(),
                pi: "bb".to_string(),
            },
        )),
    };
    let org = c
        .claimable_organization_create(&request)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(org.organization_id.as_deref(), Some("org-1"));
}

#[tokio::test]
async fn claimable_organization_create_reports_a_proof_of_work_rejection() {
    let s = MockServer::start().await;
    let c = Client::with_base_url(s.uri(), "", "");

    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .respond_with(
            ResponseTemplate::new(400)
                .insert_header("Retry-After", "4")
                .set_body_json(serde_json::json!({
                    "status": 400,
                    "error": "BAD_REQUEST: proof_of_work_too_early: Send it again in 4 s."
                })),
        )
        .mount(&s)
        .await;

    let err = c
        .claimable_organization_create(&ClaimableOrganizationPostRequest::default())
        .await
        .unwrap_err();
    match err {
        Error::ProofOfWork {
            code, retry_after, ..
        } => {
            assert_eq!(code, "proof_of_work_too_early");
            assert_eq!(retry_after, Some(std::time::Duration::from_secs(4)));
        }
        other => panic!("expected Error::ProofOfWork, got {other:?}"),
    }
}

#[tokio::test]
async fn claimable_organization_create_keeps_other_400s_as_api_errors() {
    let s = MockServer::start().await;
    let c = Client::with_base_url(s.uri(), "", "");

    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": "BAD_REQUEST: Invalid body"
        })))
        .mount(&s)
        .await;

    let err = c
        .claimable_organization_create(&ClaimableOrganizationPostRequest::default())
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::Api { status: 400, .. }),
        "expected Error::Api 400, got {err:?}"
    );
}

#[tokio::test]
async fn claimable_challenge_create_sends_the_algorithms_without_auth() {
    let s = MockServer::start().await;
    let c = Client::with_base_url(s.uri(), "", "");

    Mock::given(method("POST"))
        .and(path("/v1/claimable/challenge"))
        .and(body_json(serde_json::json!({
            "algorithms": ["vdf-wesolowski-rsa2048-v1"]
        })))
        .respond_with(ok_json(serde_json::json!({
            "challenge": "token-1",
            "algorithm": "vdf-wesolowski-rsa2048-v1",
            "seed": "ab",
            "t": 10000000,
            "notBefore": "2026-11-25T12:00:10Z",
            "expiresAt": "2026-11-25T12:10:00Z"
        })))
        .expect(1)
        .mount(&s)
        .await;

    let request = ClaimableChallengePostRequest {
        algorithms: Some(vec!["vdf-wesolowski-rsa2048-v1".to_string()]),
    };
    let challenge = c
        .claimable_challenge_create(&request)
        .await
        .unwrap()
        .result
        .unwrap();
    let ClaimableChallenge::ClaimableVdfChallenge(challenge) = challenge else {
        panic!("expected a VDF challenge, got {challenge:?}");
    };
    assert_eq!(challenge.challenge.as_deref(), Some("token-1"));
    assert_eq!(
        challenge.algorithm,
        Some(ClaimableVdfChallengeAlgorithm::VdfWesolowskiRsa2048V1)
    );
    assert_eq!(challenge.seed.as_deref(), Some("ab"));
    assert_eq!(challenge.t, Some(10_000_000));
    assert_eq!(
        challenge.not_before,
        Some("2026-11-25T12:00:10Z".parse().unwrap())
    );
    assert_eq!(
        challenge.expires_at,
        Some("2026-11-25T12:10:00Z".parse().unwrap())
    );

    let requests = s.received_requests().await.unwrap();
    assert!(!requests[0].headers.contains_key("authorization"));
}

#[tokio::test]
async fn claimable_challenge_create_posts_an_empty_body_by_default() {
    let s = MockServer::start().await;
    let c = Client::with_base_url(s.uri(), "", "");

    Mock::given(method("POST"))
        .and(path("/v1/claimable/challenge"))
        .and(body_json(serde_json::json!({})))
        .respond_with(ok_json(
            serde_json::json!({ "algorithm": "vdf-new-v2", "rounds": 7 }),
        ))
        .expect(1)
        .mount(&s)
        .await;

    let challenge = c
        .claimable_challenge_create(&ClaimableChallengePostRequest::default())
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(
        challenge,
        ClaimableChallenge::Unknown(serde_json::json!({ "algorithm": "vdf-new-v2", "rounds": 7 }))
    );
}

#[tokio::test]
async fn claimable_challenge_create_reports_an_unsupported_algorithm_list() {
    let s = MockServer::start().await;
    let c = Client::with_base_url(s.uri(), "", "");

    Mock::given(method("POST"))
        .and(path("/v1/claimable/challenge"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": "BAD_REQUEST: proof_of_work_unsupported: Update the client.",
            "requestId": "stub-400"
        })))
        .expect(1)
        .mount(&s)
        .await;

    let request = ClaimableChallengePostRequest {
        algorithms: Some(vec!["vdf-old-v0".to_string()]),
    };
    let err = c.claimable_challenge_create(&request).await.unwrap_err();
    assert!(
        matches!(&err, Error::ProofOfWork { code, .. } if code == "proof_of_work_unsupported"),
        "expected Error::ProofOfWork proof_of_work_unsupported, got {err:?}"
    );
}

// ===========================================================================
// Claim
// ===========================================================================

#[tokio::test]
async fn claim_create_posts_an_empty_body_with_basic_auth() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path("/v1/claimable/claim/org-1"))
        .and(basic_auth("key", "secret"))
        .and(body_json(serde_json::json!({})))
        .respond_with(ok_json(serde_json::json!({
            "claimUrl": "https://console.clickhouse.cloud/claim/token-1",
            "expiresAt": "2026-11-28T10:00:00Z"
        })))
        .expect(1)
        .mount(&s)
        .await;

    let claim = c
        .claim_create("org-1", &ClaimPostRequest::default())
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(
        claim.claim_url.as_deref(),
        Some("https://console.clickhouse.cloud/claim/token-1")
    );
    assert_eq!(
        claim.expires_at,
        Some("2026-11-28T10:00:00Z".parse().unwrap())
    );
}

#[tokio::test]
async fn claim_get_reads_a_denied_claim() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/claimable/claim/org-1"))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(serde_json::json!({
            "status": "denied",
            "claimedAt": null
        })))
        .expect(1)
        .mount(&s)
        .await;

    let status = c.claim_get("org-1").await.unwrap().result.unwrap();
    assert_eq!(status.status.as_deref(), Some("denied"));
    assert_eq!(status.claimed_at, None);
}

#[tokio::test]
async fn claim_get_keeps_an_unknown_status() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/claimable/claim/org-1"))
        .respond_with(ok_json(serde_json::json!({
            "status": "expired",
            "claimedAt": "2026-11-24T09:30:00Z"
        })))
        .mount(&s)
        .await;

    let status = c.claim_get("org-1").await.unwrap().result.unwrap();
    assert_eq!(status.status.as_deref(), Some("expired"));
    assert_eq!(
        status.claimed_at,
        Some("2026-11-24T09:30:00Z".parse().unwrap())
    );
}

#[tokio::test]
async fn claim_get_reports_a_claim_not_started() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/claimable/claim/org-1"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "No claim was started."
        })))
        .mount(&s)
        .await;

    let err = c.claim_get("org-1").await.unwrap_err();
    assert!(
        matches!(&err, Error::Api { status: 404, message } if message == "No claim was started."),
        "unexpected error: {err:?}"
    );
}

#[tokio::test]
async fn claim_create_reports_an_already_claimed_organization() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path("/v1/claimable/claim/org-1"))
        .respond_with(ResponseTemplate::new(409).set_body_json(serde_json::json!({
            "status": 409,
            "error": "Organization is already claimed."
        })))
        .expect(1)
        .mount(&s)
        .await;

    let err = c
        .claim_create("org-1", &ClaimPostRequest::default())
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::Api { status: 409, message } if message == "Organization is already claimed."),
        "unexpected error: {err:?}"
    );
}

#[tokio::test]
async fn claimable_methods_report_a_429_as_rate_limited_with_its_retry_after() {
    let (s, c) = setup().await;

    for (http_method, route) in [
        ("POST", "/v1/claimable"),
        ("POST", "/v1/claimable/claim/org-1"),
        ("GET", "/v1/claimable/claim/org-1"),
    ] {
        Mock::given(method(http_method))
            .and(path(route))
            .respond_with(
                ResponseTemplate::new(429)
                    .insert_header("Retry-After", "7")
                    .set_body_json(serde_json::json!({
                        "status": 429,
                        "error": "Rate limit exceeded"
                    })),
            )
            .mount(&s)
            .await;
    }

    let errors = [
        c.claimable_organization_create(&ClaimableOrganizationPostRequest::default())
            .await
            .unwrap_err(),
        c.claim_create("org-1", &ClaimPostRequest::default())
            .await
            .unwrap_err(),
        c.claim_get("org-1").await.unwrap_err(),
    ];
    for err in errors {
        assert!(
            matches!(
                &err,
                Error::RateLimited { message, retry_after: Some(delay) }
                    if message == "Rate limit exceeded"
                        && *delay == std::time::Duration::from_secs(7)
            ),
            "unexpected error: {err:?}"
        );
    }
}
