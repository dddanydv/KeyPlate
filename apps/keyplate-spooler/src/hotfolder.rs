use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tracing::{info, warn};
use uuid::Uuid;

use crate::model::{SpoolJob, SpoolJobStatus};
use crate::store::{SpoolStore, sanitize_file_name, unix_now};

const SUPPORTED_EXTS: &[&str] = &["pdf", "png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp"];
const POLL_INTERVAL: Duration = Duration::from_millis(1500);

fn is_supported_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') || name.starts_with("~$") || name.starts_with('_') {
        return false;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| SUPPORTED_EXTS.iter().any(|x| ext.eq_ignore_ascii_case(x)))
}

async fn scan_candidates(root: &Path) -> Vec<(PathBuf, Option<String>)> {
    let mut found = Vec::new();
    let Ok(mut rd) = tokio::fs::read_dir(root).await else {
        return found;
    };

    while let Ok(Some(entry)) = rd.next_entry().await {
        let path = entry.path();
        let Ok(ft) = entry.file_type().await else {
            continue;
        };
        if ft.is_file() && is_supported_file(&path) {
            found.push((path, None));
        } else if ft.is_dir()
            && let Some(dir_name) = path.file_name().and_then(|n| n.to_str())
            && !dir_name.starts_with('.')
            && !dir_name.starts_with('_')
            && let Ok(mut sub_rd) = tokio::fs::read_dir(&path).await
        {
            while let Ok(Some(sub_entry)) = sub_rd.next_entry().await {
                let sub_path = sub_entry.path();
                if let Ok(sub_ft) = sub_entry.file_type().await
                    && sub_ft.is_file()
                    && is_supported_file(&sub_path)
                {
                    found.push((sub_path, Some(dir_name.to_string())));
                }
            }
        }
    }
    found
}

async fn ingest_file(
    store: &SpoolStore,
    root: &Path,
    path: &Path,
    subfolder: Option<&str>,
    max_bytes: u64,
) -> anyhow::Result<()> {
    let raw_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("documento.pdf");
    let (file_name, source_ext) = sanitize_file_name(raw_name);
    let id = Uuid::new_v4().to_string();
    let dest = store.source_path(&id, &source_ext);

    let copied = tokio::fs::copy(path, &dest).await?;
    if copied == 0 || copied > max_bytes {
        let _ = tokio::fs::remove_file(&dest).await;
        anyhow::bail!("file ignorato (dimensione non valida: {copied} byte)");
    }

    let now = unix_now();
    let origin = match subfolder {
        Some(sub) => format!("HotFolder · {sub}"),
        None => "HotFolder".to_string(),
    };
    let paper_label = subfolder.unwrap_or("").to_string();

    let job = SpoolJob {
        id: id.clone(),
        file_name: file_name.clone(),
        source_ext,
        status: SpoolJobStatus::Hold,
        printer_id: String::new(),
        printer_name: "Stampante".to_string(),
        printer_ip: String::new(),
        raw_port: 9100,
        origin,
        owner_user: Some("hotfolder".to_string()),
        project_tag: subfolder.map(str::to_string),
        paper_label,
        engine_label: String::new(),
        summary: "Importato da Hot Folder · pronto per Prepress".to_string(),
        copies: 1,
        source_bytes: copied,
        payload_bytes: 0,
        payload_ext: None,
        bytes_sent: 0,
        has_source: true,
        has_payload: false,
        settings_json: None,
        created_at: now,
        updated_at: now,
        queued_at: None,
        printed_at: None,
        print_count: 0,
        last_error: None,
    };

    if let Err(e) = store.insert_job(job) {
        let _ = tokio::fs::remove_file(&dest).await;
        return Err(e);
    }

    let archive_dir = root.join("_imported");
    let _ = tokio::fs::create_dir_all(&archive_dir).await;
    let archived = archive_dir.join(format!("{now}_{file_name}"));
    if tokio::fs::rename(path, &archived).await.is_err() {
        let _ = tokio::fs::remove_file(path).await;
    }

    info!(job_id = %id, file = %file_name, bytes = copied, "Job importato da Hot Folder");
    Ok(())
}

/// Osserva periodicamente la Hot Folder e importa in stato Hold i file completi.
pub async fn run_hot_folder_watcher(store: SpoolStore, root: PathBuf, max_bytes: u64) {
    if let Err(e) = tokio::fs::create_dir_all(&root).await {
        warn!(dir = %root.display(), error = %e, "Impossibile creare la Hot Folder");
        return;
    }
    info!(dir = %root.display(), "Hot Folder attiva (Adobe / ArtCraft)");

    let mut observed: HashMap<PathBuf, u64> = HashMap::new();

    loop {
        tokio::time::sleep(POLL_INTERVAL).await;

        let candidates = scan_candidates(&root).await;
        let current_paths: HashSet<PathBuf> = candidates.iter().map(|(p, _)| p.clone()).collect();
        observed.retain(|p, _| current_paths.contains(p));

        for (path, subfolder) in candidates {
            let Ok(meta) = tokio::fs::metadata(&path).await else {
                continue;
            };
            let size = meta.len();
            if size == 0 {
                continue;
            }
            match observed.get(&path).copied() {
                Some(prev) if prev == size => {
                    observed.remove(&path);
                    if let Err(e) =
                        ingest_file(&store, &root, &path, subfolder.as_deref(), max_bytes).await
                    {
                        warn!(file = %path.display(), error = %e, "Errore importazione Hot Folder");
                    }
                }
                _ => {
                    observed.insert(path, size);
                }
            }
        }
    }
}
