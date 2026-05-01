use anyhow::Result;

pub struct Credential;

pub trait SecretStore {
    fn get(&self, service: &str) -> Result<Credential>;
}
