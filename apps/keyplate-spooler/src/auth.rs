use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result, bail};
use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::http::{HeaderMap, StatusCode, header};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::warn;
use uuid::Uuid;

use crate::model::SpoolJob;
use crate::store::unix_now;

const SESSION_TTL_SECS: u64 = 30 * 24 * 3600;
const MAX_AVATAR_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Admin,
    Operator,
    Submitter,
    Viewer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserStatus {
    Active,
    Pending,
}

fn default_user_status() -> UserStatus {
    UserStatus::Active
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role: Role,
    #[serde(default = "default_user_status")]
    pub status: UserStatus,
    #[serde(default)]
    pub avatar_data_url: Option<String>,
    pub password_hash: String,
    #[serde(default)]
    pub api_key_hash: Option<String>,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role: Role,
    pub status: UserStatus,
    pub avatar_data_url: Option<String>,
    pub has_api_key: bool,
    pub created_at: u64,
}

impl From<&StoredUser> for PublicUser {
    fn from(u: &StoredUser) -> Self {
        Self {
            id: u.id.clone(),
            username: u.username.clone(),
            display_name: u.display_name.clone(),
            role: u.role,
            status: u.status,
            avatar_data_url: u.avatar_data_url.clone(),
            has_api_key: u.api_key_hash.is_some(),
            created_at: u.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredSession {
    token_hash: String,
    user_id: String,
    expires_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthContext {
    pub user_id: Option<String>,
    pub username: String,
    pub display_name: String,
    pub role: Role,
    pub avatar_data_url: Option<String>,
    pub auth_via: String,
}

impl AuthContext {
    pub fn is_admin(&self) -> bool {
        self.role == Role::Admin
    }

    pub fn can_upload_hold(&self) -> bool {
        matches!(self.role, Role::Admin | Role::Operator | Role::Submitter)
    }

    pub fn can_print(&self) -> bool {
        matches!(self.role, Role::Admin | Role::Operator)
    }

    pub fn can_view_job(&self, job: &SpoolJob) -> bool {
        match self.role {
            Role::Admin | Role::Operator | Role::Viewer => true,
            Role::Submitter => job.owner_user.as_deref() == Some(self.username.as_str()),
        }
    }

    pub fn can_modify_job(&self, job: &SpoolJob) -> bool {
        match self.role {
            Role::Admin | Role::Operator => true,
            Role::Submitter => job.owner_user.as_deref() == Some(self.username.as_str()),
            Role::Viewer => false,
        }
    }

    pub fn can_view_all_accounting(&self) -> bool {
        matches!(self.role, Role::Admin | Role::Operator)
    }
}

#[derive(Clone)]
pub struct AuthStore {
    data_dir: PathBuf,
    static_token: Option<String>,
    users: Arc<RwLock<Vec<StoredUser>>>,
    sessions: Arc<RwLock<Vec<StoredSession>>>,
}

impl AuthStore {
    pub fn open(data_dir: PathBuf, static_token: Option<String>) -> Result<Self> {
        fs::create_dir_all(&data_dir).context("impossibile creare cartella auth")?;
        let users_path = data_dir.join("users.json");
        let users_bak = data_dir.join("users.json.bak");
        let sessions_path = data_dir.join("sessions.json");

        let users: Vec<StoredUser> = load_users_fail_closed(&users_path, &users_bak)?;

        let now = unix_now();
        let sessions: Vec<StoredSession> = if sessions_path.exists() {
            match fs::read_to_string(&sessions_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<Vec<StoredSession>>(&raw).ok())
            {
                Some(list) => list.into_iter().filter(|s| s.expires_at > now).collect(),
                None => {
                    warn!(
                        path = %sessions_path.display(),
                        "sessions.json corrotto: sessioni azzerate (fail-closed, richiesto nuovo login)"
                    );
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        Ok(Self {
            data_dir,
            static_token: static_token.filter(|t| !t.trim().is_empty()),
            users: Arc::new(RwLock::new(users)),
            sessions: Arc::new(RwLock::new(sessions)),
        })
    }

    pub fn auth_mode(&self) -> &'static str {
        if !self.users.read().expect("lock users").is_empty() {
            "multiuser"
        } else if self.static_token.is_some() {
            "token"
        } else {
            "open"
        }
    }

    pub fn has_users(&self) -> bool {
        !self.users.read().expect("lock users").is_empty()
    }

    pub fn list_users(&self) -> Vec<PublicUser> {
        let mut list: Vec<PublicUser> = self
            .users
            .read()
            .expect("lock users")
            .iter()
            .map(PublicUser::from)
            .collect();
        // Utenti in attesa di approvazione sempre in cima
        list.sort_by_key(|u| (u.status != UserStatus::Pending, u.created_at));
        list
    }

    pub fn ensure_bootstrap_admin(&self, username: &str, password: &str) -> Result<bool> {
        if self.has_users() {
            return Ok(false);
        }
        let _ = self.create_user_with_status(
            username,
            "Administrator",
            password,
            Role::Admin,
            UserStatus::Active,
            None,
        )?;
        Ok(true)
    }

    pub fn create_user(
        &self,
        username: &str,
        display_name: &str,
        password: &str,
        role: Role,
        avatar_data_url: Option<String>,
    ) -> Result<PublicUser> {
        self.create_user_with_status(
            username,
            display_name,
            password,
            role,
            UserStatus::Active,
            avatar_data_url,
        )
    }

    pub fn register_pending_user(
        &self,
        username: &str,
        display_name: &str,
        password: &str,
        avatar_data_url: Option<String>,
    ) -> Result<PublicUser> {
        if !self.has_users() {
            bail!("nessun amministratore configurato: esegui prima la creazione dell'Admin");
        }
        self.create_user_with_status(
            username,
            display_name,
            password,
            Role::Submitter,
            UserStatus::Pending,
            avatar_data_url,
        )
    }

    fn create_user_with_status(
        &self,
        username: &str,
        display_name: &str,
        password: &str,
        role: Role,
        status: UserStatus,
        avatar_data_url: Option<String>,
    ) -> Result<PublicUser> {
        let uname = username.trim().to_ascii_lowercase();
        if uname.len() < 2
            || !uname
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            bail!("username non valido (usa almeno 2 caratteri alfanumerici, _, -, .)");
        }
        if password.len() < 6 {
            bail!("la password deve contenere almeno 6 caratteri");
        }
        let dname = if display_name.trim().is_empty() {
            uname.clone()
        } else {
            display_name.trim().to_string()
        };
        let avatar = validate_avatar(avatar_data_url)?;

        let hash = hash_password(password)?;
        let mut guard = self.users.write().expect("lock users");
        if guard.iter().any(|u| u.username == uname) {
            bail!("utente '{uname}' già esistente");
        }
        let user = StoredUser {
            id: Uuid::new_v4().to_string(),
            username: uname,
            display_name: dname,
            role,
            status,
            avatar_data_url: avatar,
            password_hash: hash,
            api_key_hash: None,
            created_at: unix_now(),
        };
        let public = PublicUser::from(&user);
        guard.push(user);
        self.persist_users_locked(&guard)?;
        Ok(public)
    }

    pub fn approve_user(&self, id: &str, role: Option<Role>) -> Result<Option<PublicUser>> {
        let mut guard = self.users.write().expect("lock users");
        let Some(user) = guard.iter_mut().find(|u| u.id == id) else {
            return Ok(None);
        };
        user.status = UserStatus::Active;
        if let Some(r) = role {
            user.role = r;
        }
        let public = PublicUser::from(&*user);
        self.persist_users_locked(&guard)?;
        Ok(Some(public))
    }

    pub fn update_user_role(&self, id: &str, new_role: Role) -> Result<Option<PublicUser>> {
        let mut guard = self.users.write().expect("lock users");
        let active_admins = guard
            .iter()
            .filter(|u| u.role == Role::Admin && u.status == UserStatus::Active)
            .count();
        let Some(user) = guard.iter_mut().find(|u| u.id == id) else {
            return Ok(None);
        };
        if user.role == Role::Admin
            && user.status == UserStatus::Active
            && new_role != Role::Admin
            && active_admins <= 1
        {
            bail!("impossibile declassare l'ultimo amministratore attivo");
        }
        user.role = new_role;
        let public = PublicUser::from(&*user);
        self.persist_users_locked(&guard)?;
        Ok(Some(public))
    }

    pub fn update_avatar(
        &self,
        id: &str,
        avatar_data_url: Option<String>,
    ) -> Result<Option<PublicUser>> {
        let clean = validate_avatar(avatar_data_url)?;
        let mut guard = self.users.write().expect("lock users");
        let Some(user) = guard.iter_mut().find(|u| u.id == id) else {
            return Ok(None);
        };
        user.avatar_data_url = clean;
        let public = PublicUser::from(&*user);
        self.persist_users_locked(&guard)?;
        Ok(Some(public))
    }

    pub fn update_profile(
        &self,
        user_id: &str,
        new_username: Option<&str>,
        new_display_name: Option<&str>,
    ) -> Result<Option<PublicUser>> {
        let mut guard = self.users.write().expect("lock users");
        let clean_uname = match new_username.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => {
                let u = raw.to_ascii_lowercase();
                if u.len() < 2
                    || !u
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                {
                    bail!("username non valido (usa almeno 2 caratteri alfanumerici, _, -, .)");
                }
                if guard
                    .iter()
                    .any(|other| other.id != user_id && other.username == u)
                {
                    bail!("username '{u}' già in uso");
                }
                Some(u)
            }
            None => None,
        };

        let Some(user) = guard.iter_mut().find(|u| u.id == user_id) else {
            return Ok(None);
        };
        if let Some(u) = clean_uname {
            user.username = u;
        }
        if let Some(dn) = new_display_name.map(str::trim).filter(|s| !s.is_empty()) {
            user.display_name = dn.to_string();
        }
        let public = PublicUser::from(&*user);
        self.persist_users_locked(&guard)?;
        Ok(Some(public))
    }

    pub fn change_password(
        &self,
        user_id: &str,
        current_password: &str,
        new_password: &str,
        keep_token: Option<&str>,
    ) -> Result<()> {
        if new_password.len() < 6 {
            bail!("la nuova password deve contenere almeno 6 caratteri");
        }
        let existing_hash = {
            let guard = self.users.read().expect("lock users");
            guard
                .iter()
                .find(|u| u.id == user_id)
                .map(|u| u.password_hash.clone())
        };
        let Some(existing_hash) = existing_hash else {
            bail!("utente non trovato");
        };
        if !verify_password(current_password, &existing_hash) {
            bail!("password attuale non corretta");
        }

        let new_hash = hash_password(new_password)?;
        {
            let mut guard = self.users.write().expect("lock users");
            if let Some(u) = guard.iter_mut().find(|u| u.id == user_id) {
                u.password_hash = new_hash;
            }
            self.persist_users_locked(&guard)?;
        }

        let keep_hash = keep_token.map(sha256_hex);
        let mut sess = self.sessions.write().expect("lock sessions");
        sess.retain(|s| {
            s.user_id != user_id || keep_hash.as_deref() == Some(s.token_hash.as_str())
        });
        let _ = self.persist_sessions_locked(&sess);
        Ok(())
    }

    pub fn admin_reset_password(
        &self,
        target_user_id: &str,
        new_password: Option<&str>,
    ) -> Result<Option<String>> {
        let plain = match new_password.map(str::trim).filter(|s| !s.is_empty()) {
            Some(p) => {
                if p.len() < 6 {
                    bail!("la password deve contenere almeno 6 caratteri");
                }
                p.to_string()
            }
            None => generate_temp_password(),
        };
        let new_hash = hash_password(&plain)?;
        {
            let mut guard = self.users.write().expect("lock users");
            let Some(user) = guard.iter_mut().find(|u| u.id == target_user_id) else {
                return Ok(None);
            };
            user.password_hash = new_hash;
            self.persist_users_locked(&guard)?;
        }
        let mut sess = self.sessions.write().expect("lock sessions");
        sess.retain(|s| s.user_id != target_user_id);
        let _ = self.persist_sessions_locked(&sess);
        Ok(Some(plain))
    }

    pub fn cli_reset_password_by_username(&self, username: &str, new_password: &str) -> Result<()> {
        if new_password.len() < 6 {
            bail!("la nuova password deve contenere almeno 6 caratteri");
        }
        let uname = username.trim().to_ascii_lowercase();
        let uid = {
            let guard = self.users.read().expect("lock users");
            guard
                .iter()
                .find(|u| u.username == uname)
                .map(|u| u.id.clone())
        };
        let Some(uid) = uid else {
            bail!("utente '{uname}' non trovato");
        };
        let _ = self.admin_reset_password(&uid, Some(new_password))?;
        Ok(())
    }

    pub fn delete_user(&self, id: &str) -> Result<bool> {
        let mut guard = self.users.write().expect("lock users");
        let Some(pos) = guard.iter().position(|u| u.id == id) else {
            return Ok(false);
        };
        if guard[pos].role == Role::Admin && guard[pos].status == UserStatus::Active {
            let admin_count = guard
                .iter()
                .filter(|u| u.role == Role::Admin && u.status == UserStatus::Active)
                .count();
            if admin_count <= 1 {
                bail!("impossibile eliminare l'ultimo amministratore attivo");
            }
        }
        guard.remove(pos);
        self.persist_users_locked(&guard)?;
        drop(guard);

        let mut sess = self.sessions.write().expect("lock sessions");
        sess.retain(|s| s.user_id != id);
        let _ = self.persist_sessions_locked(&sess);
        Ok(true)
    }

    pub fn rotate_api_key(&self, user_id: &str) -> Result<Option<String>> {
        let raw_key = generate_secret_token("kpk_");
        let key_hash = sha256_hex(&raw_key);
        let mut guard = self.users.write().expect("lock users");
        let Some(user) = guard.iter_mut().find(|u| u.id == user_id) else {
            return Ok(None);
        };
        user.api_key_hash = Some(key_hash);
        self.persist_users_locked(&guard)?;
        Ok(Some(raw_key))
    }

    pub fn login(&self, username: &str, password: &str) -> Result<(String, PublicUser)> {
        let uname = username.trim().to_ascii_lowercase();
        let user = {
            let guard = self.users.read().expect("lock users");
            guard.iter().find(|u| u.username == uname).cloned()
        };
        let Some(u) = user else {
            bail!("credenziali non valide");
        };
        if !verify_password(password, &u.password_hash) {
            bail!("credenziali non valide");
        }
        if u.status == UserStatus::Pending {
            bail!("account in attesa di approvazione da parte di un amministratore");
        }

        let token = generate_secret_token("kps_");
        let now = unix_now();
        let mut sess = self.sessions.write().expect("lock sessions");
        sess.retain(|s| s.expires_at > now);
        sess.push(StoredSession {
            token_hash: sha256_hex(&token),
            user_id: u.id.clone(),
            expires_at: now + SESSION_TTL_SECS,
        });
        self.persist_sessions_locked(&sess)?;
        Ok((token, PublicUser::from(&u)))
    }

    pub fn logout_token(&self, raw_token: &str) -> Result<bool> {
        let hash = sha256_hex(raw_token);
        let mut sess = self.sessions.write().expect("lock sessions");
        let before = sess.len();
        sess.retain(|s| s.token_hash != hash);
        let removed = sess.len() != before;
        if removed {
            self.persist_sessions_locked(&sess)?;
        }
        Ok(removed)
    }

    pub fn authenticate(
        &self,
        headers: &HeaderMap,
        query_token: Option<&str>,
    ) -> Result<AuthContext, (StatusCode, String)> {
        let supplied = extract_token(headers, query_token);
        let mode = self.auth_mode();

        if mode == "open" {
            return Ok(AuthContext {
                user_id: None,
                username: "lan".to_string(),
                display_name: "Open LAN".to_string(),
                role: Role::Admin,
                avatar_data_url: None,
                auth_via: "open".to_string(),
            });
        }

        let Some(tok) = supplied.filter(|s| !s.is_empty()) else {
            return Err((
                StatusCode::UNAUTHORIZED,
                "Autenticazione richiesta (token o sessione mancante).".to_string(),
            ));
        };

        if let Some(ref expected) = self.static_token
            && ct_eq(tok, expected)
        {
            return Ok(AuthContext {
                user_id: None,
                username: "service-token".to_string(),
                display_name: "Service Token".to_string(),
                role: Role::Admin,
                avatar_data_url: None,
                auth_via: "static_token".to_string(),
            });
        }

        let hash = sha256_hex(tok);
        let now = unix_now();
        let sess_user_id = {
            let sess = self.sessions.read().expect("lock sessions");
            sess.iter()
                .find(|s| s.token_hash == hash && s.expires_at > now)
                .map(|s| s.user_id.clone())
        };

        let users = self.users.read().expect("lock users");
        if let Some(uid) = sess_user_id
            && let Some(u) = users
                .iter()
                .find(|u| u.id == uid && u.status == UserStatus::Active)
        {
            return Ok(AuthContext {
                user_id: Some(u.id.clone()),
                username: u.username.clone(),
                display_name: u.display_name.clone(),
                role: u.role,
                avatar_data_url: u.avatar_data_url.clone(),
                auth_via: "session".to_string(),
            });
        }

        if let Some(u) = users.iter().find(|u| {
            u.status == UserStatus::Active && u.api_key_hash.as_deref() == Some(hash.as_str())
        }) {
            return Ok(AuthContext {
                user_id: Some(u.id.clone()),
                username: u.username.clone(),
                display_name: u.display_name.clone(),
                role: u.role,
                avatar_data_url: u.avatar_data_url.clone(),
                auth_via: "api_key".to_string(),
            });
        }

        Err((
            StatusCode::UNAUTHORIZED,
            "Token o sessione non valida o scaduta.".to_string(),
        ))
    }

    /// Autentica richieste IPP provando token/Bearer e poi HTTP Basic Auth.
    pub fn authenticate_ipp(&self, headers: &HeaderMap) -> Option<AuthContext> {
        if let Ok(ctx) = self.authenticate(headers, None) {
            return Some(ctx);
        }
        let raw_auth = headers.get(header::AUTHORIZATION)?.to_str().ok()?.trim();
        let b64 = raw_auth
            .strip_prefix("Basic ")
            .or_else(|| raw_auth.strip_prefix("basic "))?
            .trim();
        let decoded = decode_base64(b64)?;
        let cred = String::from_utf8(decoded).ok()?;
        let (username, password) = cred.split_once(':')?;

        if let Some(ref expected) = self.static_token
            && ct_eq(password, expected)
        {
            return Some(AuthContext {
                user_id: None,
                username: "service-token".to_string(),
                display_name: "Service Token".to_string(),
                role: Role::Admin,
                avatar_data_url: None,
                auth_via: "basic_token".to_string(),
            });
        }

        let uname = username.trim().to_ascii_lowercase();
        let user = {
            let guard = self.users.read().expect("lock users");
            guard
                .iter()
                .find(|u| u.username == uname && u.status == UserStatus::Active)
                .cloned()
        }?;
        if !verify_password(password, &user.password_hash) {
            return None;
        }
        Some(AuthContext {
            user_id: Some(user.id),
            username: user.username,
            display_name: user.display_name,
            role: user.role,
            avatar_data_url: user.avatar_data_url,
            auth_via: "basic".to_string(),
        })
    }

    fn persist_users_locked(&self, users: &[StoredUser]) -> Result<()> {
        write_json_atomic(&self.data_dir.join("users.json"), users, true)
    }

    fn persist_sessions_locked(&self, sessions: &[StoredSession]) -> Result<()> {
        write_json_atomic(&self.data_dir.join("sessions.json"), sessions, true)
    }
}

fn load_users_fail_closed(users_path: &Path, bak_path: &Path) -> Result<Vec<StoredUser>> {
    if !users_path.exists() {
        return Ok(Vec::new());
    }
    let primary_err = match fs::read_to_string(users_path) {
        Ok(raw) => match serde_json::from_str::<Vec<StoredUser>>(&raw) {
            Ok(list) => return Ok(list),
            Err(e) => format!("JSON non valido: {e}"),
        },
        Err(e) => format!("errore lettura: {e}"),
    };

    if bak_path.exists()
        && let Ok(bak_raw) = fs::read_to_string(bak_path)
        && let Ok(recovered) = serde_json::from_str::<Vec<StoredUser>>(&bak_raw)
    {
        warn!(
            path = %users_path.display(),
            error = %primary_err,
            "users.json corrotto: ripristinato automaticamente da users.json.bak"
        );
        let _ = write_json_atomic(users_path, &recovered, true);
        return Ok(recovered);
    }

    bail!(
        "users.json corrotto ({primary_err}) e nessun backup valido in users.json.bak: avvio bloccato (fail-closed) per impedire il degrado in modalità aperta."
    );
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if !clean.len().is_multiple_of(4) {
        return None;
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.as_chunks::<4>().0 {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        } else if chunk[3] != b'=' {
            return None;
        }
    }
    Some(out)
}

fn validate_avatar(raw: Option<String>) -> Result<Option<String>> {
    let Some(s) = raw.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if s.len() > MAX_AVATAR_BYTES {
        bail!("foto profilo troppo pesante (max 256 KB)");
    }
    let allowed = s.starts_with("data:image/png;base64,")
        || s.starts_with("data:image/jpeg;base64,")
        || s.starts_with("data:image/webp;base64,");
    if !allowed {
        bail!("formato avatar non supportato (usa PNG, JPEG o WebP)");
    }
    Ok(Some(s))
}

pub fn extract_token<'a>(headers: &'a HeaderMap, query_token: Option<&'a str>) -> Option<&'a str> {
    headers
        .get("x-keyplate-token")
        .and_then(|v| v.to_str().ok())
        .or_else(|| {
            headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("Bearer "))
        })
        .or(query_token)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn write_json_atomic<T: Serialize + ?Sized>(
    path: &Path,
    data: &T,
    restrict_perms: bool,
) -> Result<()> {
    use std::io::Write as _;

    let tmp = path.with_extension("json.tmp");
    let bak = path.with_extension("json.bak");
    let json = serde_json::to_string_pretty(data)?;

    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if restrict_perms {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = restrict_perms;

    {
        let mut f = opts.open(&tmp)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
    }

    if path.exists() {
        let _ = fs::copy(path, &bak);
        #[cfg(unix)]
        if restrict_perms {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&bak, fs::Permissions::from_mode(0o600));
        }
    }

    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path)?;
    }

    #[cfg(unix)]
    if restrict_perms {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow::anyhow!("errore hashing password Argon2: {e}"))?;
    Ok(hash.to_string())
}

fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn generate_secret_token(prefix: &str) -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(prefix.len() + 64);
    out.push_str(prefix);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn generate_temp_password() -> String {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut raw = [0u8; 8];
    OsRng.fill_bytes(&mut raw);
    let mut out = String::from("kp-");
    for (i, b) in raw.iter().enumerate() {
        if i == 4 {
            out.push('-');
        }
        out.push(ALPHABET[(*b as usize) % ALPHABET.len()] as char);
    }
    out
}

fn ct_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiuser_pending_approval_role_change_and_avatar_flow() {
        let dir = std::env::temp_dir().join(format!("kp_auth_test_{}", Uuid::new_v4()));
        let auth = AuthStore::open(dir.clone(), None).unwrap();

        let admin = auth
            .create_user("alice", "Alice Admin", "supersecret", Role::Admin, None)
            .unwrap();

        // Auto-registrazione -> pending, login bloccato finché l'Admin non approva
        let pending = auth
            .register_pending_user(
                "bob",
                "Bob Graphic",
                "bobpass123",
                Some("data:image/png;base64,AAAA".to_string()),
            )
            .unwrap();
        assert_eq!(pending.status, UserStatus::Pending);
        assert!(auth.login("bob", "bobpass123").is_err());

        // Approvazione con ruolo Operator
        let approved = auth
            .approve_user(&pending.id, Some(Role::Operator))
            .unwrap()
            .unwrap();
        assert_eq!(approved.status, UserStatus::Active);
        assert_eq!(approved.role, Role::Operator);
        let (tok, _) = auth.login("bob", "bobpass123").unwrap();
        assert!(tok.starts_with("kps_"));

        // Promozione ad Admin e declassamento a Viewer (ultimo admin protetto)
        let promoted = auth.update_user_role(&pending.id, Role::Admin).unwrap().unwrap();
        assert_eq!(promoted.role, Role::Admin);
        let demoted = auth.update_user_role(&pending.id, Role::Viewer).unwrap().unwrap();
        assert_eq!(demoted.role, Role::Viewer);
        assert!(auth.update_user_role(&admin.id, Role::Operator).is_err());

        // Aggiornamento avatar
        let updated = auth
            .update_avatar(&admin.id, Some("data:image/webp;base64,BBBB".to_string()))
            .unwrap()
            .unwrap();
        assert!(updated.avatar_data_url.is_some());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupted_users_json_fails_closed_and_recovers_from_backup() {
        let dir = std::env::temp_dir().join(format!("kp_auth_failclosed_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let users_file = dir.join("users.json");

        // 1. Corruzione senza backup -> DEVE fallire (mai degradare in "open")
        fs::write(&users_file, "{corrupt json").unwrap();
        assert!(AuthStore::open(dir.clone(), None).is_err());

        // 2. File troncato a 0 byte senza backup -> DEVE fallire
        fs::write(&users_file, "").unwrap();
        assert!(AuthStore::open(dir.clone(), None).is_err());

        // 3. Ripristino automatico da users.json.bak se presente
        let _ = fs::remove_file(&users_file);
        let auth = AuthStore::open(dir.clone(), None).unwrap();
        auth.create_user("admin", "Admin", "secret123", Role::Admin, None)
            .unwrap();
        // Seconda modifica crea users.json.bak
        auth.update_profile(
            &auth.list_users()[0].id,
            None,
            Some("Studio Admin"),
        )
        .unwrap();
        fs::write(&users_file, "{broken").unwrap();

        let recovered = AuthStore::open(dir.clone(), None).unwrap();
        assert_eq!(recovered.auth_mode(), "multiuser");
        assert!(recovered.login("admin", "secret123").is_ok());

        // 4. Verifica HTTP Basic Auth per IPP
        let mut hdrs = HeaderMap::new();
        // "admin:secret123" in Base64 -> YWRtaW46c2VjcmV0MTIz
        hdrs.insert(
            header::AUTHORIZATION,
            "Basic YWRtaW46c2VjcmV0MTIz".parse().unwrap(),
        );
        let ctx = recovered.authenticate_ipp(&hdrs).expect("basic auth valida");
        assert_eq!(ctx.username, "admin");
        assert_eq!(ctx.auth_via, "basic");

        let _ = fs::remove_dir_all(dir);
    }
}