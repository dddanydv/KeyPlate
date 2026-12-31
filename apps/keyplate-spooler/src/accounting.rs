use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::SpoolJob;
use crate::store::unix_now;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountingEntry {
    pub id: String,
    pub timestamp: u64,
    pub job_id: String,
    pub file_name: String,
    pub username: String,
    pub origin: String,
    pub project_tag: Option<String>,
    pub printer_id: String,
    pub printer_name: String,
    pub paper_label: String,
    pub color_mode: String,
    pub copies: u32,
    pub estimated_pages: u32,
    pub payload_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BucketTotals {
    pub jobs: usize,
    pub copies: u64,
    pub pages: u64,
    pub color_pages: u64,
    pub mono_pages: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountingReport {
    pub total_jobs: usize,
    pub total_copies: u64,
    pub total_pages: u64,
    pub color_pages: u64,
    pub mono_pages: u64,
    pub total_bytes: u64,
    pub by_user: BTreeMap<String, BucketTotals>,
    pub by_project: BTreeMap<String, BucketTotals>,
    pub entries: Vec<AccountingEntry>,
}

#[derive(Clone)]
pub struct AccountingStore {
    log_path: PathBuf,
    write_lock: Arc<Mutex<()>>,
}

impl AccountingStore {
    pub fn open(data_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&data_dir)?;
        Ok(Self {
            log_path: data_dir.join("accounting.jsonl"),
            write_lock: Arc::new(Mutex::new(())),
        })
    }

    pub fn record_printed_job(&self, job: &SpoolJob, total_bytes: u64) -> Result<AccountingEntry> {
        let color_mode = infer_color_mode(job);
        let copies = job.copies.max(1);
        let entry = AccountingEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: unix_now(),
            job_id: job.id.clone(),
            file_name: job.file_name.clone(),
            username: job
                .owner_user
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| job.origin.clone()),
            origin: job.origin.clone(),
            project_tag: job.project_tag.clone().filter(|s| !s.trim().is_empty()),
            printer_id: job.printer_id.clone(),
            printer_name: job.printer_name.clone(),
            paper_label: job.paper_label.clone(),
            color_mode,
            copies,
            estimated_pages: copies,
            payload_bytes: total_bytes,
        };

        let _guard = self.write_lock.lock().expect("lock accounting");
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)?;
        let line = serde_json::to_string(&entry)?;
        writeln!(f, "{line}")?;
        Ok(entry)
    }

    pub fn query(
        &self,
        from_unix: Option<u64>,
        to_unix: Option<u64>,
        username: Option<&str>,
        project_tag: Option<&str>,
    ) -> AccountingReport {
        let raw = fs::read_to_string(&self.log_path).unwrap_or_default();
        let mut entries: Vec<AccountingEntry> = raw
            .lines()
            .filter_map(|l| serde_json::from_str::<AccountingEntry>(l).ok())
            .filter(|e| from_unix.is_none_or(|f| e.timestamp >= f))
            .filter(|e| to_unix.is_none_or(|t| e.timestamp <= t))
            .filter(|e| {
                username.is_none_or(|u| e.username.eq_ignore_ascii_case(u))
            })
            .filter(|e| {
                project_tag.is_none_or(|p| {
                    e.project_tag
                        .as_deref()
                        .is_some_and(|tag| tag.eq_ignore_ascii_case(p))
                })
            })
            .collect();

        entries.sort_by_key(|a| std::cmp::Reverse(a.timestamp));

        let mut total_copies = 0u64;
        let mut total_pages = 0u64;
        let mut color_pages = 0u64;
        let mut mono_pages = 0u64;
        let mut total_bytes = 0u64;
        let mut by_user: BTreeMap<String, BucketTotals> = BTreeMap::new();
        let mut by_project: BTreeMap<String, BucketTotals> = BTreeMap::new();

        for e in &entries {
            let pages = u64::from(e.estimated_pages);
            let copies = u64::from(e.copies);
            let is_mono = e.color_mode == "mono";
            total_copies += copies;
            total_pages += pages;
            total_bytes += e.payload_bytes;
            if is_mono {
                mono_pages += pages;
            } else {
                color_pages += pages;
            }

            let u_bucket = by_user.entry(e.username.clone()).or_default();
            u_bucket.jobs += 1;
            u_bucket.copies += copies;
            u_bucket.pages += pages;
            if is_mono {
                u_bucket.mono_pages += pages;
            } else {
                u_bucket.color_pages += pages;
            }

            if let Some(ref tag) = e.project_tag {
                let p_bucket = by_project.entry(tag.clone()).or_default();
                p_bucket.jobs += 1;
                p_bucket.copies += copies;
                p_bucket.pages += pages;
                if is_mono {
                    p_bucket.mono_pages += pages;
                } else {
                    p_bucket.color_pages += pages;
                }
            }
        }

        AccountingReport {
            total_jobs: entries.len(),
            total_copies,
            total_pages,
            color_pages,
            mono_pages,
            total_bytes,
            by_user,
            by_project,
            entries,
        }
    }

    pub fn to_csv(entries: &[AccountingEntry]) -> String {
        let mut out = String::from(
            "timestamp,job_id,username,origin,project_tag,printer_name,file_name,paper_label,color_mode,copies,estimated_pages,payload_bytes\n",
        );
        for e in entries {
            let row = [
                e.timestamp.to_string(),
                csv_escape(&e.job_id),
                csv_escape(&e.username),
                csv_escape(&e.origin),
                csv_escape(e.project_tag.as_deref().unwrap_or("")),
                csv_escape(&e.printer_name),
                csv_escape(&e.file_name),
                csv_escape(&e.paper_label),
                csv_escape(&e.color_mode),
                e.copies.to_string(),
                e.estimated_pages.to_string(),
                e.payload_bytes.to_string(),
            ]
            .join(",");
            out.push_str(&row);
            out.push('\n');
        }
        out
    }
}

fn infer_color_mode(job: &SpoolJob) -> String {
    let hay = format!("{} {}", job.engine_label, job.summary).to_ascii_lowercase();
    if hay.contains("mono")
        || hay.contains("gray")
        || hay.contains("grigi")
        || hay.contains("b&n")
        || hay.contains("b/n")
    {
        "mono".to_string()
    } else {
        "color".to_string()
    }
}

fn csv_escape(raw: &str) -> String {
    if raw.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", raw.replace('"', "\"\""))
    } else {
        raw.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SpoolJobStatus;

    #[test]
    fn accounting_records_aggregates_and_exports_csv() {
        let dir = std::env::temp_dir().join(format!("kp_acct_test_{}", Uuid::new_v4()));
        let acct = AccountingStore::open(dir.clone()).unwrap();

        let job = SpoolJob {
            id: "job-1".to_string(),
            file_name: "Locandina, A3.pdf".to_string(),
            source_ext: "pdf".to_string(),
            status: SpoolJobStatus::Printed,
            printer_id: "c224e".to_string(),
            printer_name: "bizhub C224e".to_string(),
            printer_ip: "192.168.1.252".to_string(),
            raw_port: 9100,
            origin: "Studio PC".to_string(),
            owner_user: Some("alice".to_string()),
            project_tag: Some("Cliente-Rossi".to_string()),
            paper_label: "A3 Patinata 170g".to_string(),
            engine_label: "RIP ICC CMYK".to_string(),
            summary: "CMYK FOGRA39".to_string(),
            copies: 5,
            source_bytes: 1024,
            payload_bytes: 4096,
            payload_ext: Some("ps".to_string()),
            bytes_sent: 4096,
            has_source: true,
            has_payload: true,
            settings_json: None,
            created_at: 100,
            updated_at: 100,
            queued_at: Some(100),
            printed_at: Some(105),
            print_count: 1,
            last_error: None,
        };

        acct.record_printed_job(&job, 4096).unwrap();
        let report = acct.query(None, None, Some("alice"), Some("Cliente-Rossi"));
        assert_eq!(report.total_jobs, 1);
        assert_eq!(report.color_pages, 5);
        assert_eq!(report.mono_pages, 0);

        let csv = AccountingStore::to_csv(&report.entries);
        assert!(csv.contains("\"Locandina, A3.pdf\""));
        assert!(csv.contains("Cliente-Rossi"));

        let _ = fs::remove_dir_all(dir);
    }
}