use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use flate2::read::GzDecoder;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::{info, warn};

const GITHUB_LATEST_URL: &str = "https://api.github.com/repos/dddanydv/KeyPlate/releases/latest";
const MIN_BINARY_BYTES: usize = 512 * 1024;
const MAX_UI_ARCHIVE_EXTRACTED_BYTES: u64 = 32 * 1024 * 1024;
const MAX_UI_ARCHIVE_FILES: usize = 512;

#[derive(Debug, Clone, Serialize)]
pub struct SpoolerUpdateStatus {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: u64,
    pub target_platform: String,
    pub exe_path: String,
    pub can_self_update: bool,
    pub cannot_update_reason: Option<String>,
    pub is_admin: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpoolerUpdateApplyResult {
    pub ok: bool,
    pub previous_version: String,
    pub updated_to: String,
    pub asset_name: String,
    pub sha256_verified: bool,
    pub ui_updated: bool,
    pub restarting: bool,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: Option<String>,
    html_url: Option<String>,
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn target_platform_label() -> String {
    #[cfg(all(target_os = "linux", target_env = "musl"))]
    {
        format!("linux-{}-musl", std::env::consts::ARCH)
    }
    #[cfg(not(all(target_os = "linux", target_env = "musl")))]
    {
        format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
    }
}

pub fn expected_asset_candidates() -> Vec<&'static str> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "musl"))]
    {
        vec!["keyplate-spooler-linux-x64-musl", "keyplate-spooler-linux-x64"]
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64", not(target_env = "musl")))]
    {
        vec!["keyplate-spooler-linux-x64", "keyplate-spooler-linux-x64-musl"]
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        vec!["keyplate-spooler-linux-arm64-musl", "keyplate-spooler-linux-arm64"]
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        vec!["keyplate-spooler-macos-arm64"]
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        vec!["keyplate-spooler-macos-x64", "keyplate-spooler-macos-arm64"]
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        vec!["keyplate-spooler-windows-x64.exe"]
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        vec![
            "keyplate-spooler-windows-arm64.exe",
            "keyplate-spooler-windows-x64.exe",
        ]
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
    )))]
    {
        vec![]
    }
}

pub fn compare_semver(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| -> [u32; 3] {
        let clean = s.trim().trim_start_matches(['v', 'V']);
        let main = clean.split(['-', '+']).next().unwrap_or(clean);
        let mut out = [0u32; 3];
        for (idx, part) in main.split('.').take(3).enumerate() {
            out[idx] = part.parse::<u32>().unwrap_or(0);
        }
        out
    };
    parse(a).cmp(&parse(b))
}

fn build_http_client(timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .user_agent(format!("Keyplate-Spooler/{}", current_version()))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .context("impossibile creare client HTTP per updater")
}

fn sha256_hex_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn parse_sha256sums(sums_text: &str, target_filename: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(name_raw) = parts.next() else { continue };
        let clean_name = name_raw.trim_start_matches('*');
        if hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
            && clean_name.eq_ignore_ascii_case(target_filename)
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<()> {
    let actual = sha256_hex_bytes(bytes);
    let expected = expected_hex.trim().to_ascii_lowercase();
    if actual != expected {
        bail!("verifica SHA-256 fallita: atteso {expected}, calcolato {actual}");
    }
    Ok(())
}

fn check_exe_writable(exe_path: &Path) -> Result<(), String> {
    let Some(dir) = exe_path.parent() else {
        return Err("cartella dell'eseguibile non determinabile".to_string());
    };
    let probe = dir.join(format!(".keyplate-update-probe-{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(format!(
            "Permessi insufficienti in {} ({e}). Rendi scrivibile il binario dall'utente del servizio oppure esegui `keyplate-spooler --self-update` con sudo.",
            dir.display()
        )),
    }
}

fn validate_binary_header(bytes: &[u8]) -> Result<()> {
    if bytes.len() < MIN_BINARY_BYTES {
        bail!(
            "binario scaricato troppo piccolo ({} byte): file corrotto o incompleto",
            bytes.len()
        );
    }

    #[cfg(target_os = "linux")]
    if !bytes.starts_with(b"\x7fELF") {
        bail!("il file scaricato non e' un eseguibile Linux ELF valido");
    }

    #[cfg(target_os = "windows")]
    if !bytes.starts_with(b"MZ") {
        bail!("il file scaricato non e' un eseguibile Windows PE valido");
    }

    #[cfg(target_os = "macos")]
    {
        let valid_macho = bytes.starts_with(&[0xCF, 0xFA, 0xED, 0xFE])
            || bytes.starts_with(&[0xFE, 0xED, 0xFA, 0xCF])
            || bytes.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]);
        if !valid_macho {
            bail!("il file scaricato non e' un eseguibile macOS Mach-O valido");
        }
    }

    Ok(())
}

async fn fetch_latest_release(client: &Client) -> Result<Option<GhRelease>> {
    let resp = client
        .get(GITHUB_LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("impossibile contattare GitHub Releases")?;

    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        bail!("GitHub Releases API HTTP {}", resp.status());
    }
    let raw_json = resp
        .text()
        .await
        .context("errore lettura risposta GitHub Releases")?;
    let rel: GhRelease =
        serde_json::from_str(&raw_json).context("JSON GitHub Releases non valido")?;
    Ok(Some(rel))
}

async fn resolve_expected_sha256(
    client: &Client,
    asset: &GhAsset,
    sums_text: Option<&str>,
) -> Option<String> {
    if let Some(ref d) = asset.digest
        && let Some(hex) = d.strip_prefix("sha256:")
        && hex.len() == 64
        && hex.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Some(hex.to_ascii_lowercase());
    }
    let _ = client;
    sums_text.and_then(|txt| parse_sha256sums(txt, &asset.name))
}

pub async fn check_update(is_admin: bool) -> Result<SpoolerUpdateStatus> {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("keyplate-spooler"));
    let writable_res = check_exe_writable(&exe_path);

    let client = build_http_client(12)?;
    let Some(rel) = fetch_latest_release(&client).await? else {
        return Ok(SpoolerUpdateStatus {
            current_version: current_version().to_string(),
            latest_version: None,
            update_available: false,
            release_url: Some("https://github.com/dddanydv/KeyPlate/releases".to_string()),
            release_notes: None,
            asset_name: None,
            asset_url: None,
            asset_size: 0,
            target_platform: target_platform_label(),
            exe_path: exe_path.display().to_string(),
            can_self_update: writable_res.is_ok(),
            cannot_update_reason: writable_res.err(),
            is_admin,
        });
    };

    let latest = rel.tag_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let update_available = latest
        .as_deref()
        .is_some_and(|tag| compare_semver(tag, current_version()).is_gt());

    let candidates = expected_asset_candidates();
    let matched = candidates
        .iter()
        .find_map(|want| rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case(want)));

    let (can_self_update, cannot_update_reason) = match (&writable_res, matched) {
        (Err(reason), _) => (false, Some(reason.clone())),
        (Ok(()), None) => (
            false,
            Some(format!(
                "Nessun binario spooler compatibile con {} trovato nella release.",
                target_platform_label()
            )),
        ),
        (Ok(()), Some(_)) => (true, None),
    };

    Ok(SpoolerUpdateStatus {
        current_version: current_version().to_string(),
        latest_version: latest,
        update_available,
        release_url: rel.html_url,
        release_notes: rel.body,
        asset_name: matched.map(|a| a.name.clone()),
        asset_url: matched.map(|a| a.browser_download_url.clone()),
        asset_size: matched.map_or(0, |a| a.size),
        target_platform: target_platform_label(),
        exe_path: exe_path.display().to_string(),
        can_self_update,
        cannot_update_reason,
        is_admin,
    })
}

pub async fn download_and_replace_binary(
    force: bool,
    ui_dir: Option<&Path>,
) -> Result<(SpoolerUpdateApplyResult, PathBuf)> {
    let exe_path = std::env::current_exe().context("impossibile determinare current_exe")?;
    if let Err(reason) = check_exe_writable(&exe_path) {
        bail!("{reason}");
    }

    let client = build_http_client(180)?;
    let rel = fetch_latest_release(&client)
        .await?
        .ok_or_else(|| anyhow::anyhow!("nessuna release disponibile su GitHub"))?;

    let latest = rel
        .tag_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("tag release mancante su GitHub"))?
        .to_string();

    if !force && !compare_semver(&latest, current_version()).is_gt() {
        bail!(
            "keyplate-spooler e' gia aggiornato alla versione {}",
            current_version()
        );
    }

    let candidates = expected_asset_candidates();
    let asset = candidates
        .iter()
        .find_map(|want| rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case(want)))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "Nessun binario spooler compatibile con {} nella release {latest}",
                target_platform_label()
            )
        })?;

    let sums_text = if let Some(sums_asset) = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
    {
        match client.get(&sums_asset.browser_download_url).send().await {
            Ok(r) if r.status().is_success() => r.text().await.ok(),
            _ => None,
        }
    } else {
        None
    };

    info!(version = %latest, asset = %asset.name, "Download aggiornamento keyplate-spooler...");
    let resp = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .context("errore download binario aggiornamento")?;
    if !resp.status().is_success() {
        bail!("download aggiornamento fallito: HTTP {}", resp.status());
    }
    let bytes = resp
        .bytes()
        .await
        .context("errore lettura byte binario aggiornamento")?;
    validate_binary_header(&bytes)?;

    let expected_sha = resolve_expected_sha256(&client, asset, sums_text.as_deref()).await;
    let sha256_verified = if let Some(ref exp) = expected_sha {
        verify_sha256(&bytes, exp)?;
        info!(asset = %asset.name, sha256 = %exp, "Verifica SHA-256 binario superata");
        true
    } else {
        warn!(asset = %asset.name, "SHA-256 non presente nella release; procedo con validazione header binario");
        false
    };

    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("cartella eseguibile non valida"))?;
    let file_name = exe_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("keyplate-spooler");
    let staging = exe_dir.join(format!(".{file_name}.new-{}", std::process::id()));
    let backup = exe_dir.join(format!("{file_name}.bak"));

    std::fs::write(&staging, &bytes)
        .with_context(|| format!("impossibile scrivere {}", staging.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&staging)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&staging, perms)?;
        let _ = std::fs::copy(&exe_path, &backup);
        std::fs::rename(&staging, &exe_path).with_context(|| {
            let _ = std::fs::remove_file(&staging);
            format!("sostituzione atomica fallita verso {}", exe_path.display())
        })?;
    }

    #[cfg(windows)]
    {
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(&exe_path, &backup).with_context(|| {
            format!("impossibile spostare vecchio eseguibile in {}", backup.display())
        })?;
        if let Err(e) = std::fs::rename(&staging, &exe_path) {
            let _ = std::fs::rename(&backup, &exe_path);
            let _ = std::fs::remove_file(&staging);
            bail!("sostituzione binario Windows fallita: {e}");
        }
    }

    // Aggiornamento opzionale sincronizzato della Web UI (ui-dist) se presente nella release
    let mut ui_updated = false;
    if let Some(target_ui_dir) = ui_dir
        && let Some(ui_asset) = rel
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("keyplate-ui-dist.tar.gz"))
    {
        match update_ui_dist_from_asset(&client, ui_asset, sums_text.as_deref(), target_ui_dir).await
        {
            Ok(()) => {
                ui_updated = true;
                info!(ui_dir = %target_ui_dir.display(), "Web UI (ui-dist) aggiornata a {latest}");
            }
            Err(e) => {
                warn!(error = %e, "Aggiornamento automatico Web UI saltato (binario spooler aggiornato correttamente)");
            }
        }
    }

    info!(version = %latest, exe = %exe_path.display(), sha256_verified, ui_updated, "Binario keyplate-spooler aggiornato");
    let msg = if ui_updated {
        format!("Spooler e Web UI aggiornati a {latest}. Riavvio in corso...")
    } else {
        format!("Spooler aggiornato a {latest}. Riavvio in corso...")
    };
    let res = SpoolerUpdateApplyResult {
        ok: true,
        previous_version: current_version().to_string(),
        updated_to: latest,
        asset_name: asset.name.clone(),
        sha256_verified,
        ui_updated,
        restarting: true,
        message: msg,
    };
    Ok((res, exe_path))
}

async fn update_ui_dist_from_asset(
    client: &Client,
    ui_asset: &GhAsset,
    sums_text: Option<&str>,
    target_ui_dir: &Path,
) -> Result<()> {
    let resp = client.get(&ui_asset.browser_download_url).send().await?;
    if !resp.status().is_success() {
        bail!("download keyplate-ui-dist.tar.gz fallito: HTTP {}", resp.status());
    }
    let archive_bytes = resp.bytes().await?;
    if let Some(exp) = resolve_expected_sha256(client, ui_asset, sums_text).await {
        verify_sha256(&archive_bytes, &exp)?;
    }

    let parent = target_ui_dir
        .parent()
        .ok_or_else(|| anyhow::anyhow!("cartella padre ui-dist non valida"))?;
    let staging = parent.join(format!(".ui-dist-new-{}", std::process::id()));
    let backup = parent.join(".ui-dist-bak");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;

    if let Err(e) = extract_ustar_gz(&archive_bytes, &staging) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    if !staging.join("index.html").is_file() {
        let _ = std::fs::remove_dir_all(&staging);
        bail!("archivio keyplate-ui-dist.tar.gz privo di index.html");
    }

    let _ = std::fs::remove_dir_all(&backup);
    if target_ui_dir.exists() {
        std::fs::rename(target_ui_dir, &backup)?;
    }
    if let Err(e) = std::fs::rename(&staging, target_ui_dir) {
        if backup.exists() {
            let _ = std::fs::rename(&backup, target_ui_dir);
        }
        let _ = std::fs::remove_dir_all(&staging);
        bail!("swap atomico ui-dist fallito: {e}");
    }
    let _ = std::fs::remove_dir_all(&backup);
    Ok(())
}

/// Estrae un archivio `.tar.gz` POSIX `ustar` validando rigorosamente i percorsi (anti path-traversal).
pub(crate) fn extract_ustar_gz(gz_bytes: &[u8], dest_dir: &Path) -> Result<()> {
    let mut decoder = GzDecoder::new(gz_bytes);
    let mut hdr = [0u8; 512];
    let mut total_extracted = 0u64;
    let mut file_count = 0usize;

    loop {
        match decoder.read_exact(&mut hdr) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        }
        if hdr.iter().all(|&b| b == 0) {
            break;
        }

        let name = read_tar_cstr(&hdr[0..100]);
        let prefix = if &hdr[257..262] == b"ustar" {
            read_tar_cstr(&hdr[345..500])
        } else {
            String::new()
        };
        let full_rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let size = parse_tar_octal(&hdr[124..136])?;
        let typeflag = hdr[156];
        let padded_blocks = size.div_ceil(512) * 512;

        // Salta PAX extended headers ('x', 'g')
        if matches!(typeflag, b'x' | b'g') {
            skip_exact(&mut decoder, padded_blocks)?;
            continue;
        }

        let rel_path = sanitize_tar_rel_path(&full_rel)?;
        match typeflag {
            b'5' => {
                if !rel_path.as_os_str().is_empty() {
                    std::fs::create_dir_all(dest_dir.join(&rel_path))?;
                }
                skip_exact(&mut decoder, padded_blocks)?;
            }
            b'0' | 0 => {
                file_count += 1;
                if file_count > MAX_UI_ARCHIVE_FILES {
                    bail!("archivio UI supera il limite massimo di {MAX_UI_ARCHIVE_FILES} file");
                }
                total_extracted = total_extracted.saturating_add(size);
                if total_extracted > MAX_UI_ARCHIVE_EXTRACTED_BYTES {
                    bail!("archivio UI supera il limite massimo di 32 MB estratti");
                }
                if rel_path.as_os_str().is_empty() {
                    bail!("nome file vuoto nell'archivio UI");
                }
                let out_path = dest_dir.join(&rel_path);
                if let Some(p) = out_path.parent() {
                    std::fs::create_dir_all(p)?;
                }
                let mut buf = vec![0u8; size as usize];
                decoder.read_exact(&mut buf)?;
                std::fs::write(&out_path, &buf)?;
                let pad = padded_blocks - size;
                if pad > 0 {
                    skip_exact(&mut decoder, pad)?;
                }
            }
            other => {
                bail!("entry tar non consentita nell'archivio UI (typeflag={other})");
            }
        }
    }
    Ok(())
}

fn read_tar_cstr(slice: &[u8]) -> String {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..end]).trim().to_string()
}

fn parse_tar_octal(slice: &[u8]) -> Result<u64> {
    let s = read_tar_cstr(slice);
    let clean = s.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\0');
    if clean.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(clean, 8).with_context(|| format!("dimensione ottale tar non valida: '{clean}'"))
}

fn skip_exact<R: std::io::Read>(reader: &mut R, mut n: u64) -> Result<()> {
    let mut scratch = [0u8; 512];
    while n > 0 {
        let step = (n as usize).min(scratch.len());
        reader.read_exact(&mut scratch[..step])?;
        n -= step as u64;
    }
    Ok(())
}

fn sanitize_tar_rel_path(raw: &str) -> Result<PathBuf> {
    if raw.contains('\\') || raw.contains(':') {
        bail!("percorso non valido nell'archivio UI: {raw}");
    }
    let trimmed = raw.trim_start_matches("./");
    let mut out = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => out.push(seg),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("path traversal rilevato nell'archivio UI: {raw}");
            }
        }
    }
    Ok(out)
}

pub fn spawn_clean_restart(exe_path: PathBuf) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(650));

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let err = std::process::Command::new(&exe_path).args(&args).exec();
            tracing::error!(error = %err, "exec() fallito durante il riavvio; uscita pulita per systemd/openrc");
            std::process::exit(0);
        }

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut cmd = std::process::Command::new("cmd.exe");
            let mut full = format!(
                "ping 127.0.0.1 -n 2 >NUL && start \"\" /B \"{}\"",
                exe_path.display()
            );
            for a in &args {
                full.push_str(&format!(" \"{}\"", a.replace('"', "\\\"")));
            }
            cmd.creation_flags(0x0800_0000).args(["/C", &full]);
            let _ = cmd.spawn();
            std::process::exit(0);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::cmp::Ordering;
    use std::io::Write as _;

    fn build_ustar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (name, data) in entries {
            let mut hdr = [0u8; 512];
            let nb = name.as_bytes();
            hdr[..nb.len()].copy_from_slice(nb);
            hdr[100..107].copy_from_slice(b"0000644");
            let sz_str = format!("{:011o}", data.len());
            hdr[124..135].copy_from_slice(sz_str.as_bytes());
            hdr[156] = b'0';
            hdr[257..263].copy_from_slice(b"ustar\0");
            hdr[263..265].copy_from_slice(b"00");
            hdr[148..156].fill(b' ');
            let csum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
            let csum_str = format!("{csum:06o}\0 ");
            hdr[148..156].copy_from_slice(csum_str.as_bytes());
            tar.extend_from_slice(&hdr);
            tar.extend_from_slice(data);
            let rem = data.len() % 512;
            if rem != 0 {
                tar.resize(tar.len() + (512 - rem), 0);
            }
        }
        tar.resize(tar.len() + 1024, 0);
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&tar).unwrap();
        enc.finish().unwrap()
    }

    #[test]
    fn compares_semver_tags_correctly() {
        assert_eq!(compare_semver("v1.1.1", "1.1.0"), Ordering::Greater);
        assert_eq!(compare_semver("1.2.0", "v1.1.9"), Ordering::Greater);
        assert_eq!(compare_semver("v1.1.0", "1.1.0"), Ordering::Equal);
        assert_eq!(compare_semver("1.0.9", "1.1.0"), Ordering::Less);
    }

    #[test]
    fn rejects_tiny_or_invalid_binaries() {
        assert!(validate_binary_header(b"tiny").is_err());
        let bad = vec![0u8; MIN_BINARY_BYTES + 16];
        assert!(validate_binary_header(&bad).is_err());
    }

    #[test]
    fn sha256_verification_and_sums_parser_work() {
        let payload = b"keyplate-release-binary-test";
        let digest = sha256_hex_bytes(payload);
        assert!(verify_sha256(payload, &digest).is_ok());
        assert!(verify_sha256(b"tampered", &digest).is_err());

        let sums = format!(
            "0000000000000000000000000000000000000000000000000000000000000000  other.bin\n{digest}  keyplate-spooler-linux-x64-musl\n"
        );
        assert_eq!(
            parse_sha256sums(&sums, "keyplate-spooler-linux-x64-musl").as_deref(),
            Some(digest.as_str())
        );
    }

    #[test]
    fn ustar_gz_extracts_clean_ui_and_rejects_traversal() {
        let dir = std::env::temp_dir().join(format!("kp_ui_tar_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let good = build_ustar_gz(&[
            ("./index.html", b"<!doctype html><h1>KeyPlate</h1>"),
            ("./assets/app.js", b"console.log('ok');"),
        ]);
        extract_ustar_gz(&good, &dir).unwrap();
        assert!(dir.join("index.html").is_file());
        assert!(dir.join("assets/app.js").is_file());

        let evil = build_ustar_gz(&[("../evil.sh", b"rm -rf /")]);
        assert!(extract_ustar_gz(&evil, &dir).is_err());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn spooler_http_client_supports_https_scheme() {
        let client = build_http_client(1).expect("build client");
        let err = client
            .get("https://127.0.0.1:1/")
            .send()
            .await
            .expect_err("loopback port 1 deve fallire");
        let mut chain = err.to_string();
        let mut src = std::error::Error::source(&err);
        while let Some(s) = src {
            chain.push_str(" | ");
            chain.push_str(&s.to_string());
            src = s.source();
        }
        assert!(
            !chain.to_ascii_lowercase().contains("scheme is not http"),
            "Backend TLS mancante in keyplate-spooler: {chain}"
        );
    }
}