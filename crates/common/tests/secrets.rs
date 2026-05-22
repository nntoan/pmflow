use pmflow_common::secrets::{
    Credential, ExposeSecret, MockSecretStore, SecretStore, SecretStoreError, Service,
};

#[test]
fn mock_store_round_trip_jira() {
    let store = MockSecretStore::new();
    let cred = Credential::new("alice".to_string(), "supersecret123".to_string());
    store.set(&Service::Jira, cred).unwrap();
    let got = store.get(&Service::Jira).unwrap();
    assert_eq!(got.username, "alice");
    assert_eq!(got.secret().expose_secret(), "supersecret123");
}

#[test]
fn mock_store_round_trip_confluence() {
    let store = MockSecretStore::new();
    let cred = Credential::new("bob".to_string(), "confpass".to_string());
    store.set(&Service::Confluence, cred).unwrap();
    let got = store.get(&Service::Confluence).unwrap();
    assert_eq!(got.username, "bob");
}

#[test]
fn mock_store_round_trip_bitbucket() {
    let store = MockSecretStore::new();
    let cred = Credential::new("carol".to_string(), "bbpass".to_string());
    store.set(&Service::Bitbucket, cred).unwrap();
    let got = store.get(&Service::Bitbucket).unwrap();
    assert_eq!(got.username, "carol");
}

#[test]
fn missing_key_returns_error() {
    let store = MockSecretStore::new();
    let err = store.get(&Service::Jira).unwrap_err();
    assert!(err.to_string().contains("no credential stored"));
}

#[test]
fn debug_redaction() {
    let cred = Credential::new("alice".to_string(), "supersecret123".to_string());
    let debug_str = format!("{cred:?}");
    println!("{debug_str}");
    assert!(debug_str.contains("REDACTED"), "debug must redact secret");
    assert!(
        !debug_str.contains("supersecret123"),
        "debug must not expose secret value"
    );
}

#[test]
fn delete_clears_entry() {
    let store = MockSecretStore::new();
    let cred = Credential::new("dave".to_string(), "pass".to_string());
    store.set(&Service::Jira, cred).unwrap();
    assert!(store.exists(&Service::Jira));
    store.delete(&Service::Jira).unwrap();
    assert!(!store.exists(&Service::Jira));
    assert!(store.get(&Service::Jira).is_err());
}

#[test]
fn exists_returns_correct_bool() {
    let store = MockSecretStore::new();
    assert!(!store.exists(&Service::Jira));
    store
        .set(
            &Service::Jira,
            Credential::new("u".to_string(), "p".to_string()),
        )
        .unwrap();
    assert!(store.exists(&Service::Jira));
}

#[test]
fn secret_string_debug_redacts() {
    let cred = Credential::new("user".to_string(), "supersecret123".to_string());
    let debug = format!("{:?}", cred.secret());
    assert!(debug.contains("REDACTED"));
    assert!(!debug.contains("supersecret123"));
}

/// Exercises the real OS keyring backend (macOS Security framework / Linux secret-service /
/// Windows credential vault). `#[ignore]`d by default so CI without keychain access skips it.
/// Run with: `cargo test -p pmflow-common --test secrets -- --ignored keyring_roundtrip`.
///
/// Uses a sentinel service name `Llm("smoketest-{pid}")` so it cannot collide with real user
/// credentials in `pmflow.jira` / `pmflow.confluence` / `pmflow.bitbucket`.
///
/// REGRESSION GUARD: keyring 3.x requires explicit backend feature flags
/// (`apple-native`, `windows-native`, `sync-secret-service`). Without them, set_password
/// silently writes to a mock in-memory store and get_password fails in a fresh process.
/// This test fails fast if the workspace ever drops those feature flags.
#[test]
#[ignore]
fn keyring_roundtrip() {
    use pmflow_common::secrets::KeyringStore;
    let store = KeyringStore::new();
    let svc = Service::Llm(format!("smoketest-{}", std::process::id()));
    // PID suffix prevents collisions when multiple test processes run concurrently.
    match store.delete(&svc) {
        Ok(()) | Err(SecretStoreError::NotFound) => {}
        Err(e) => panic!("pre-clean keyring entry failed: {e}"),
    }

    let cred = Credential::new("testuser".to_string(), "testpass_roundtrip".to_string());
    store.set(&svc, cred).unwrap();
    let got = store.get(&svc).unwrap();
    println!(
        "set then get returns username={} secret=<redacted>",
        got.username
    );
    assert_eq!(got.username, "testuser");
    assert_eq!(got.secret().expose_secret(), "testpass_roundtrip");
    store.delete(&svc).unwrap();
    assert!(!store.exists(&svc));
}
