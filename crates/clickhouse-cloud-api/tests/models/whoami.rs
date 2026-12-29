use clickhouse_cloud_api::models::*;

#[test]
fn whoami_variants_tolerate_missing_and_null_fields() {
    for wire in [
        serde_json::json!({}),
        serde_json::json!({
            "actorType": null, "userId": null, "email": null, "name": null,
            "organizations": null
        }),
    ] {
        let user: WhoamiUser = serde_json::from_value(wire).unwrap();
        assert_eq!(user, WhoamiUser::default());
        assert_eq!(serde_json::to_value(user).unwrap(), serde_json::json!({}));
    }
    for wire in [
        serde_json::json!({}),
        serde_json::json!({
            "actorType": null, "keyId": null, "name": null, "organizationId": null,
            "attrs": null
        }),
    ] {
        let key: WhoamiApiKey = serde_json::from_value(wire).unwrap();
        assert_eq!(key, WhoamiApiKey::default());
        assert_eq!(serde_json::to_value(key).unwrap(), serde_json::json!({}));
    }
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"organizationId": null, "organizationName": null}),
    ] {
        let org: WhoamiOrganization = serde_json::from_value(wire).unwrap();
        assert_eq!(org, WhoamiOrganization::default());
        assert_eq!(serde_json::to_value(org).unwrap(), serde_json::json!({}));
    }
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"claimable": null}),
    ] {
        let attrs: WhoamiApiKeyAttrs = serde_json::from_value(wire).unwrap();
        assert_eq!(attrs, WhoamiApiKeyAttrs::default());
        assert_eq!(serde_json::to_value(attrs).unwrap(), serde_json::json!({}));
    }
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"expiresAt": null}),
    ] {
        let claimable: WhoamiApiKeyClaimable = serde_json::from_value(wire).unwrap();
        assert_eq!(claimable, WhoamiApiKeyClaimable::default());
        assert_eq!(
            serde_json::to_value(claimable).unwrap(),
            serde_json::json!({})
        );
    }
}

#[test]
fn whoami_api_key_carries_the_claimable_deadline_of_its_organization() {
    let wire = serde_json::json!({
        "actorType": "apiKey", "keyId": "key-1", "name": "agent",
        "organizationId": "5fae43a3-0000-4000-8000-000000000001",
        "attrs": {
            "claimable": {"expiresAt": "2026-12-19T15:00:00.000Z", "futureFact": 1},
            "otherFact": {}
        }
    });
    let whoami: Whoami = serde_json::from_value(wire).unwrap();
    let Whoami::WhoamiApiKey(key) = &whoami else {
        panic!("expected the API-key variant, got {whoami:?}");
    };
    let expires_at = key
        .attrs
        .as_ref()
        .and_then(|attrs| attrs.claimable.as_ref())
        .and_then(|claimable| claimable.expires_at);
    assert_eq!(
        expires_at,
        Some("2026-12-19T15:00:00Z".parse::<jiff::Timestamp>().unwrap())
    );
    assert_eq!(
        serde_json::to_value(&whoami).unwrap()["attrs"]["claimable"]["expiresAt"]
            .as_str()
            .unwrap()
            .parse::<jiff::Timestamp>()
            .unwrap(),
        expires_at.unwrap()
    );
}

#[test]
fn whoami_api_key_tells_empty_attrs_from_missing_attrs() {
    let empty: WhoamiApiKey =
        serde_json::from_value(serde_json::json!({"actorType": "apiKey", "attrs": {}})).unwrap();
    assert_eq!(empty.attrs, Some(WhoamiApiKeyAttrs { claimable: None }));
    assert_eq!(
        serde_json::to_value(&empty).unwrap()["attrs"],
        serde_json::json!({})
    );

    let undated: WhoamiApiKey = serde_json::from_value(
        serde_json::json!({"actorType": "apiKey", "attrs": {"claimable": {}}}),
    )
    .unwrap();
    assert_eq!(
        undated.attrs,
        Some(WhoamiApiKeyAttrs {
            claimable: Some(WhoamiApiKeyClaimable::default())
        })
    );
    assert_eq!(
        serde_json::to_value(&undated).unwrap()["attrs"],
        serde_json::json!({"claimable": {}})
    );

    let missing: WhoamiApiKey =
        serde_json::from_value(serde_json::json!({"actorType": "apiKey"})).unwrap();
    assert_eq!(missing.attrs, None);
    assert!(
        serde_json::to_value(&missing)
            .unwrap()
            .get("attrs")
            .is_none()
    );
}

#[test]
fn whoami_dispatches_on_actor_type_and_tolerates_sparse_variants() {
    let user: Whoami = serde_json::from_value(serde_json::json!({"actorType": "user"})).unwrap();
    assert_eq!(
        user,
        Whoami::WhoamiUser(WhoamiUser {
            actor_type: Some(WhoamiUserActortype::User),
            ..Default::default()
        })
    );
    assert_eq!(user.to_string(), "WhoamiUser");

    // `name` is shared by both variants; dispatch must follow `actorType`.
    let key: Whoami = serde_json::from_value(serde_json::json!({
        "actorType": "apiKey", "name": "ci key", "organizations": null
    }))
    .unwrap();
    assert_eq!(
        key,
        Whoami::WhoamiApiKey(WhoamiApiKey {
            actor_type: Some(WhoamiApiKeyActortype::ApiKey),
            name: Some("ci key".into()),
            ..Default::default()
        })
    );
    assert_eq!(key.to_string(), "WhoamiApiKey");
}

#[test]
fn whoami_keeps_unknown_absent_or_malformed_actor_types_verbatim() {
    for wire in [
        serde_json::json!({"actorType": "serviceAccount", "name": "sa"}),
        serde_json::json!({"name": "no discriminator"}),
        serde_json::json!({"actorType": null, "keyId": "key-1"}),
        // Recognized discriminator whose payload no longer fits the variant.
        serde_json::json!({"actorType": "user", "organizations": "not-a-list"}),
        serde_json::json!({
            "actorType": "apiKey", "keyId": "key-1",
            "attrs": {"claimable": {"expiresAt": "soon"}}
        }),
    ] {
        let whoami: Whoami = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(whoami, Whoami::Unknown(wire.clone()));
        assert_eq!(serde_json::to_value(&whoami).unwrap(), wire);
        assert_eq!(whoami.to_string(), wire.to_string());
    }
}

#[test]
fn whoami_actor_types_preserve_unknown_values() {
    let user: WhoamiUserActortype = serde_json::from_str("\"futureUser\"").unwrap();
    assert_eq!(user, WhoamiUserActortype::Unknown("futureUser".into()));
    assert_eq!(user.to_string(), "futureUser");
    assert_eq!(WhoamiUserActortype::User.to_string(), "user");
    let key: WhoamiApiKeyActortype = serde_json::from_str("\"futureKey\"").unwrap();
    assert_eq!(key, WhoamiApiKeyActortype::Unknown("futureKey".into()));
    assert_eq!(WhoamiApiKeyActortype::ApiKey.to_string(), "apiKey");
}
