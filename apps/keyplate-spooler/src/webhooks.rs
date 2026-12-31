use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::broadcast;
use tracing::{info, warn};
use uuid::Uuid;

use crate::model::SpoolJob;
use crate::store::unix_now;

pub const DEFAULT_WEBHOOK_EVENTS: &[&str] = &["job.created", "job.printed", "job.error"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebhookEndpoint {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default = "default_events")]
    pub events: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicWebhook {
    pub id: String,
    pub url: String,
    pub has_secret: bool,
    pub events: Vec<String>,
    pub enabled: bool,
    pub created_at: u64,
}

impl From<&WebhookEndpoint> for PublicWebhook {
    fn from(w: &WebhookEndpoint) -> Self {
        Self {
            id: w.id.clone(),
            url: w.url.clone(),
            has_secret: w.secret.as_deref().is_some_and(|s| !s.is_empty()),
            events: w.events.clone(),
            enabled: w.enabled,
            created_at: w.created_at,
        }
    }
}

fn default_events() -> Vec<String> {
    DEFAULT_WEBHOOK_EVENTS.iter().map(|s| (*s).to_string()).collect()
}

fn default_true() -> bool {
    true
}

#[derive(Clone)]
pub struct WebhookStore {
    file_path: PathBuf,
    hooks: Arc<RwLock<Vec<WebhookEndpoint>>>,
    client: reqwest::Client,
}

impl WebhookStore {
    pub fn open(data_dir: PathBuf, cli_webhook_url: Option<String>) -> Result<Self> {
        fs::create_dir_all(&data_dir).context("impossibile creare cartella dati webhook")?;
        let file_path = data_dir.join("webhooks.json");
        let mut hooks: Vec<WebhookEndpoint> = if file_path.exists() {
            let raw = fs::read_to_string(&file_path).context("lettura webhooks.json fallita")?;
            serde_json::from_str(&raw).unwrap_or_default()
        } else {
            Vec::new()
        };

        if let Some(url) = cli_webhook_url
            .map(|s| s.trim().to_string())
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            && !hooks.iter().any(|h| h.url == url)
        {
            hooks.push(WebhookEndpoint {
                id: "cli-default".to_string(),
                url,
                secret: None,
                events: default_events(),
                enabled: true,
                created_at: unix_now(),
            });
        }

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .build()
            .context("errore creazione client HTTP webhook")?;

        Ok(Self {
            file_path,
            hooks: Arc::new(RwLock::new(hooks)),
            client,
        })
    }

    fn persist_locked(&self, hooks: &[WebhookEndpoint]) -> Result<()> {
        let tmp = self.file_path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(hooks)?;
        fs::write(&tmp, json)?;
        if fs::rename(&tmp, &self.file_path).is_err() {
            let _ = fs::remove_file(&self.file_path);
            fs::rename(&tmp, &self.file_path)?;
        }
        Ok(())
    }

    pub fn list(&self) -> Vec<PublicWebhook> {
        self.hooks
            .read()
            .expect("lock webhooks")
            .iter()
            .map(PublicWebhook::from)
            .collect()
    }

    pub fn add(
        &self,
        url: &str,
        secret: Option<String>,
        events: Option<Vec<String>>,
    ) -> Result<PublicWebhook> {
        let clean_url = url.trim().to_string();
        if !clean_url.starts_with("http://") && !clean_url.starts_with("https://") {
            bail!("URL webhook non valido (deve iniziare con http:// o https://)");
        }
        let clean_events: Vec<String> = match events {
            Some(list) if !list.is_empty() => list
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            _ => default_events(),
        };
        let entry = WebhookEndpoint {
            id: Uuid::new_v4().to_string(),
            url: clean_url,
            secret: secret
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            events: if clean_events.is_empty() {
                default_events()
            } else {
                clean_events
            },
            enabled: true,
            created_at: unix_now(),
        };
        let public = PublicWebhook::from(&entry);
        let mut guard = self.hooks.write().expect("lock webhooks");
        guard.push(entry);
        self.persist_locked(&guard)?;
        Ok(public)
    }

    pub fn remove(&self, id: &str) -> Result<bool> {
        let mut guard = self.hooks.write().expect("lock webhooks");
        let before = guard.len();
        guard.retain(|h| h.id != id);
        if guard.len() == before {
            return Ok(false);
        }
        self.persist_locked(&guard)?;
        Ok(true)
    }

    pub async fn test_endpoint(&self, id: &str) -> Result<u16> {
        let target = {
            let guard = self.hooks.read().expect("lock webhooks");
            guard.iter().find(|h| h.id == id).cloned()
        };
        let Some(hook) = target else {
            bail!("webhook non trovato");
        };
        let payload = serde_json::json!({
            "event": "webhook.test",
            "timestamp": unix_now(),
            "message": "Keyplate Spooler webhook test OK"
        });
        self.deliver_once(&hook, "webhook.test", &payload).await
    }

    pub async fn dispatch_job_event(&self, event: &str, job: &SpoolJob) {
        let matching: Vec<WebhookEndpoint> = {
            let guard = self.hooks.read().expect("lock webhooks");
            guard
                .iter()
                .filter(|h| {
                    h.enabled
                        && (h.events.iter().any(|e| e == "*" || e == event))
                })
                .cloned()
                .collect()
        };
        if matching.is_empty() {
            return;
        }
        let payload = serde_json::json!({
            "event": event,
            "timestamp": unix_now(),
            "job": job,
        });
        for hook in matching {
            match self.deliver_once(&hook, event, &payload).await {
                Ok(status) => {
                    info!(webhook_id = %hook.id, event = %event, status, "Webhook consegnato");
                }
                Err(e) => {
                    warn!(webhook_id = %hook.id, event = %event, error = %e, "Invio webhook fallito");
                }
            }
        }
    }

    async fn deliver_once(
        &self,
        hook: &WebhookEndpoint,
        event: &str,
        payload: &serde_json::Value,
    ) -> Result<u16> {
        let body = serde_json::to_vec(payload)?;
        let mut req = self
            .client
            .post(&hook.url)
            .header("Content-Type", "application/json")
            .header("User-Agent", format!("Keyplate-Spooler/{}", env!("CARGO_PKG_VERSION")))
            .header("X-Keyplate-Event", event);

        if let Some(ref sec) = hook.secret
            && !sec.is_empty()
        {
            let sig = hmac_sha256_hex(sec.as_bytes(), &body);
            req = req.header("X-Keyplate-Signature", format!("sha256={sig}"));
        }

        let resp = req.body(body).send().await?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            bail!("HTTP {status} da {}", hook.url);
        }
        Ok(status)
    }
}

pub async fn run_webhook_worker(
    store: WebhookStore,
    mut rx: broadcast::Receiver<(String, SpoolJob)>,
) {
    loop {
        match rx.recv().await {
            Ok((event, job)) => {
                let s = store.clone();
                tokio::spawn(async move {
                    s.dispatch_job_event(&event, &job).await;
                });
            }
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }
}

/// Calcola HMAC-SHA256 (RFC 2104) in esadecimale minuscolo usando `sha2::Sha256`.
pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    const BLOCK_SIZE: usize = 64;
    let mut k_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = Sha256::digest(key);
        k_block[..hashed.len()].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut o_key_pad = [0x5cu8; BLOCK_SIZE];
    let mut i_key_pad = [0x36u8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        o_key_pad[i] ^= k_block[i];
        i_key_pad[i] ^= k_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(i_key_pad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(o_key_pad);
    outer.update(inner_hash);
    let mac = outer.finalize();

    let mut hex = String::with_capacity(mac.len() * 2);
    for b in mac {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_sha256_matches_rfc4231_vector() {
        let sig = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            sig,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn webhook_store_persists_and_deletes() {
        let dir = std::env::temp_dir().join(format!("kp_wh_test_{}", Uuid::new_v4()));
        let store = WebhookStore::open(dir.clone(), None).unwrap();
        let added = store
            .add("https://example.invalid/hook", Some("segreto".to_string()), None)
            .unwrap();
        assert!(added.has_secret);
        assert_eq!(store.list().len(), 1);

        let reopened = WebhookStore::open(dir.clone(), None).unwrap();
        assert_eq!(reopened.list().len(), 1);
        assert!(reopened.remove(&added.id).unwrap());
        assert!(reopened.list().is_empty());

        let _ = fs::remove_dir_all(dir);
    }
}