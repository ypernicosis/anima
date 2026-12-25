// Port of KiCad 10.0.8 common/oauth/secure_token_store.cpp.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::vcs::{delete_secret, get_secret, store_secret};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OauthTokenSet {
    pub access_token: String,
    pub refresh_token: String,
    pub id_token: String,
    pub token_type: String,
    pub scope: String,
    pub expires_at: i64,
}

impl OauthTokenSet {
    pub fn to_json(&self) -> Value {
        json!({
            "access_token": self.access_token,
            "refresh_token": self.refresh_token,
            "id_token": self.id_token,
            "token_type": self.token_type,
            "scope": self.scope,
            "expires_at": self.expires_at,
        })
    }

    pub fn from_json(json: &Value) -> Option<OauthTokenSet> {
        let text = |key: &str| json.get(key)?.as_str().map(str::to_owned);
        Some(OauthTokenSet {
            access_token: text("access_token")?,
            refresh_token: text("refresh_token")?,
            id_token: text("id_token")?,
            token_type: text("token_type")?,
            scope: text("scope")?,
            expires_at: json.get("expires_at")?.as_i64()?,
        })
    }
}

pub trait SecretBackend {
    fn store_secret(&mut self, service: &str, key: &str, secret: &str) -> bool;
    fn get_secret(&self, service: &str, key: &str) -> Option<String>;
    fn delete_secret(&mut self, service: &str, key: &str) -> bool;
}

pub struct PlatformSecretBackend;

impl SecretBackend for PlatformSecretBackend {
    fn store_secret(&mut self, service: &str, key: &str, secret: &str) -> bool {
        store_secret(service, key, secret)
    }

    fn get_secret(&self, service: &str, key: &str) -> Option<String> {
        get_secret(service, key)
    }

    fn delete_secret(&mut self, service: &str, key: &str) -> bool {
        delete_secret(service, key)
    }
}

#[derive(Default)]
pub struct MemorySecretBackend {
    entries: HashMap<String, String>,
}

impl SecretBackend for MemorySecretBackend {
    fn store_secret(&mut self, service: &str, key: &str, secret: &str) -> bool {
        self.entries.insert(format!("{service}::{key}"), secret.to_owned());
        true
    }

    fn get_secret(&self, service: &str, key: &str) -> Option<String> {
        self.entries.get(&format!("{service}::{key}")).filter(|secret| !secret.is_empty()).cloned()
    }

    fn delete_secret(&mut self, service: &str, key: &str) -> bool {
        self.entries.remove(&format!("{service}::{key}"));
        true
    }
}

pub struct SecureTokenStore {
    backend: Box<dyn SecretBackend>,
}

impl SecureTokenStore {
    pub fn new(backend: Box<dyn SecretBackend>) -> SecureTokenStore {
        SecureTokenStore { backend }
    }

    pub fn platform() -> SecureTokenStore {
        SecureTokenStore::new(Box::new(PlatformSecretBackend))
    }

    pub fn store_tokens(&mut self, provider_id: &str, account_id: &str, tokens: &OauthTokenSet) -> bool {
        self.backend.store_secret(&SecureTokenStore::make_service_name(provider_id), account_id, &tokens.to_json().to_string())
    }

    pub fn load_tokens(&self, provider_id: &str, account_id: &str) -> Option<OauthTokenSet> {
        let secret = self.backend.get_secret(&SecureTokenStore::make_service_name(provider_id), account_id).filter(|secret| !secret.is_empty())?;
        OauthTokenSet::from_json(&serde_json::from_str(&secret).ok()?)
    }

    pub fn delete_tokens(&mut self, provider_id: &str, account_id: &str) -> bool {
        self.backend.delete_secret(&SecureTokenStore::make_service_name(provider_id), account_id)
    }

    pub fn make_service_name(provider_id: &str) -> String {
        format!("org.kicad.remote_provider.{provider_id}")
    }
}
