use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use zeroize::Zeroizing;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Service {
    Jira,
    Confluence,
    Bitbucket,
    Llm(String),
}

impl Service {
    pub fn keyring_name(&self) -> String {
        match self {
            Service::Jira => "pmflow.jira".to_string(),
            Service::Confluence => "pmflow.confluence".to_string(),
            Service::Bitbucket => "pmflow.bitbucket".to_string(),
            Service::Llm(provider) => format!("pmflow.llm.{provider}"),
        }
    }
}

pub struct SecretString(Zeroizing<String>);

impl SecretString {
    pub fn new(s: String) -> Self {
        Self(Zeroizing::new(s))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Clone for SecretString {
    fn clone(&self) -> Self {
        Self(Zeroizing::new(self.0.as_str().to_string()))
    }
}

impl Default for SecretString {
    fn default() -> Self {
        Self(Zeroizing::new(String::new()))
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<redacted>")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<redacted>")
    }
}

pub struct Credential {
    pub username: String,
    secret: SecretString,
}

impl Credential {
    pub fn new(username: String, secret: String) -> Self {
        Self {
            username,
            secret: SecretString::new(secret),
        }
    }

    pub fn secret(&self) -> &SecretString {
        &self.secret
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credential")
            .field("username", &self.username)
            .field("secret", &self.secret)
            .finish()
    }
}

pub trait SecretStore: Send + Sync {
    fn get(&self, service: &Service) -> Result<Credential>;
    fn set(&self, service: &Service, cred: Credential) -> Result<()>;
    fn delete(&self, service: &Service) -> Result<()>;
    fn exists(&self, service: &Service) -> bool;
}

pub struct KeyringStore;

impl KeyringStore {
    pub fn new() -> Self {
        Self
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for KeyringStore {
    fn get(&self, service: &Service) -> Result<Credential> {
        let keyring_name = service.keyring_name();
        let entry = keyring::Entry::new(&keyring_name, "pmflow")
            .map_err(|e| anyhow!("keyring entry error: {e}"))?;
        let raw = entry
            .get_password()
            .map_err(|e| anyhow!("keyring get failed for {}: {e}", keyring_name))?;
        let parsed: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| anyhow!("credential parse error: {e}"))?;
        let username = parsed["u"]
            .as_str()
            .ok_or_else(|| anyhow!("missing username in stored credential"))?
            .to_string();
        let secret = parsed["s"]
            .as_str()
            .ok_or_else(|| anyhow!("missing secret in stored credential"))?
            .to_string();
        Ok(Credential::new(username, secret))
    }

    fn set(&self, service: &Service, cred: Credential) -> Result<()> {
        let keyring_name = service.keyring_name();
        let entry = keyring::Entry::new(&keyring_name, "pmflow")
            .map_err(|e| anyhow!("keyring entry error: {e}"))?;
        let payload = serde_json::json!({
            "u": cred.username,
            "s": cred.secret().expose(),
        })
        .to_string();
        entry
            .set_password(&payload)
            .map_err(|e| anyhow!("keyring set failed: {e}"))
    }

    fn delete(&self, service: &Service) -> Result<()> {
        let keyring_name = service.keyring_name();
        let entry = keyring::Entry::new(&keyring_name, "pmflow")
            .map_err(|e| anyhow!("keyring entry error: {e}"))?;
        entry
            .delete_credential()
            .map_err(|e| anyhow!("keyring delete failed: {e}"))
    }

    fn exists(&self, service: &Service) -> bool {
        let keyring_name = service.keyring_name();
        let Ok(entry) = keyring::Entry::new(&keyring_name, "pmflow") else {
            return false;
        };
        entry.get_password().is_ok()
    }
}

pub struct MockSecretStore {
    store: Mutex<HashMap<String, (String, String)>>,
}

impl MockSecretStore {
    pub fn new() -> Self {
        Self {
            store: Mutex::new(HashMap::new()),
        }
    }
}

impl Default for MockSecretStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for MockSecretStore {
    fn get(&self, service: &Service) -> Result<Credential> {
        let store = self.store.lock().expect("lock poisoned");
        let (username, secret) = store
            .get(&service.keyring_name())
            .ok_or_else(|| anyhow!("no credential stored for {}", service.keyring_name()))?;
        Ok(Credential::new(username.clone(), secret.clone()))
    }

    fn set(&self, service: &Service, cred: Credential) -> Result<()> {
        let mut store = self.store.lock().expect("lock poisoned");
        store.insert(
            service.keyring_name(),
            (cred.username.clone(), cred.secret().expose().to_string()),
        );
        Ok(())
    }

    fn delete(&self, service: &Service) -> Result<()> {
        let mut store = self.store.lock().expect("lock poisoned");
        store
            .remove(&service.keyring_name())
            .ok_or_else(|| anyhow!("no credential to delete for {}", service.keyring_name()))?;
        Ok(())
    }

    fn exists(&self, service: &Service) -> bool {
        let store = self.store.lock().expect("lock poisoned");
        store.contains_key(&service.keyring_name())
    }
}
