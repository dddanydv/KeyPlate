use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use keyplate_net::snmp::{VendorCounterOids, parse_oid_str};
use serde::{Deserialize, Serialize};
use thiserror::Error;

const MAX_PROFILE_YAML_BYTES: usize = 128 * 1024;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("errore I/O profilo stampante: {0}")]
    Io(#[from] std::io::Error),
    #[error("profilo YAML troppo grande ({0} byte, max {MAX_PROFILE_YAML_BYTES})")]
    TooLarge(usize),
    #[error("YAML profilo non valido: {0}")]
    Yaml(#[from] yaml_serde::Error),
    #[error("validazione profilo fallita: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportTier {
    Verified,
    Community,
    Generic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterProtocolsSpec {
    #[serde(default = "default_raw_port")]
    pub raw_port: u16,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub pdf_direct: bool,
    #[serde(default)]
    pub scanner: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterCapabilitiesSpec {
    #[serde(default = "default_true")]
    pub color: bool,
    #[serde(default = "default_true")]
    pub duplex: bool,
    #[serde(default = "default_paper_size")]
    pub max_paper_size: String,
    #[serde(default)]
    pub min_gsm: Option<u16>,
    #[serde(default)]
    pub max_gsm: Option<u16>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterPjlSpec {
    pub color_matching: BTreeMap<String, String>,
    pub media_types: BTreeMap<String, String>,
    pub extra_init: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SnmpCounterOidStrings {
    pub total_color: Option<String>,
    pub total_mono: Option<String>,
    pub copy_total: Option<String>,
    pub print_total: Option<String>,
    pub scan_total: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterSnmpSpec {
    pub enterprise_oid: Option<String>,
    pub counters: SnmpCounterOidStrings,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterPpdSpec {
    pub recommended_file: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterQuirksSpec {
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterModelSpec {
    pub schema_version: u32,
    pub id: String,
    pub vendor: String,
    pub family: String,
    pub models: Vec<String>,
    #[serde(default)]
    pub match_patterns: Vec<String>,
    pub status: SupportTier,
    #[serde(default)]
    pub controller: Option<String>,
    pub protocols: PrinterProtocolsSpec,
    pub capabilities: PrinterCapabilitiesSpec,
    #[serde(default)]
    pub pjl: PrinterPjlSpec,
    #[serde(default)]
    pub snmp: PrinterSnmpSpec,
    #[serde(default)]
    pub ppd: PrinterPpdSpec,
    #[serde(default)]
    pub quirks: PrinterQuirksSpec,
}

impl PrinterModelSpec {
    pub fn validate(&self) -> Result<(), CatalogError> {
        if self.schema_version != 1 {
            return Err(CatalogError::Validation(format!(
                "schema_version non supportata: {} (atteso 1)",
                self.schema_version
            )));
        }
        if !self.id.contains('/') || self.id.trim().is_empty() {
            return Err(CatalogError::Validation(format!(
                "id profilo non valido '{}'",
                self.id
            )));
        }
        if self.vendor.trim().is_empty() || self.family.trim().is_empty() {
            return Err(CatalogError::Validation(format!(
                "vendor o family vuoti in '{}'",
                self.id
            )));
        }
        if self.models.is_empty() || self.protocols.languages.is_empty() {
            return Err(CatalogError::Validation(format!(
                "models o languages vuoti in '{}'",
                self.id
            )));
        }
        if let Some(ref oid) = self.snmp.enterprise_oid {
            parse_oid_str(oid).ok_or_else(|| {
                CatalogError::Validation(format!("enterprise_oid non valido: {oid}"))
            })?;
        }
        for (field, raw) in [
            ("total_color", &self.snmp.counters.total_color),
            ("total_mono", &self.snmp.counters.total_mono),
            ("copy_total", &self.snmp.counters.copy_total),
            ("print_total", &self.snmp.counters.print_total),
            ("scan_total", &self.snmp.counters.scan_total),
        ] {
            if let Some(oid) = raw {
                parse_oid_str(oid).ok_or_else(|| {
                    CatalogError::Validation(format!("OID SNMP '{field}' non valido: {oid}"))
                })?;
            }
        }
        Ok(())
    }

    pub fn snmp_counter_oids(&self) -> Option<VendorCounterOids> {
        let oids = VendorCounterOids {
            total_color: self.snmp.counters.total_color.as_deref().and_then(parse_oid_str),
            total_mono: self.snmp.counters.total_mono.as_deref().and_then(parse_oid_str),
            copy_total: self.snmp.counters.copy_total.as_deref().and_then(parse_oid_str),
            print_total: self.snmp.counters.print_total.as_deref().and_then(parse_oid_str),
            scan_total: self.snmp.counters.scan_total.as_deref().and_then(parse_oid_str),
        };
        if oids.is_empty() { None } else { Some(oids) }
    }
}

pub fn parse_printer_profile_yaml(yaml: &str) -> Result<PrinterModelSpec, CatalogError> {
    if yaml.len() > MAX_PROFILE_YAML_BYTES {
        return Err(CatalogError::TooLarge(yaml.len()));
    }
    let spec: PrinterModelSpec = yaml_serde::from_str(yaml)?;
    spec.validate()?;
    Ok(spec)
}

pub fn load_printer_profile_file(path: &Path) -> Result<PrinterModelSpec, CatalogError> {
    parse_printer_profile_yaml(&fs::read_to_string(path)?)
}

pub fn load_catalog_from_dir(dir: &Path) -> Result<Vec<PrinterModelSpec>, CatalogError> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    collect_yaml_profiles(dir, &mut out)?;
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

fn collect_yaml_profiles(dir: &Path, out: &mut Vec<PrinterModelSpec>) -> Result<(), CatalogError> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_yaml_profiles(&path, out)?;
            continue;
        }
        let ext = path.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase());
        if matches!(ext.as_deref(), Some("yaml" | "yml")) {
            out.push(load_printer_profile_file(&path)?);
        }
    }
    Ok(())
}

const BUNDLED_PROFILES: &[&str] = &[
    include_str!("../../../profiles/printers/brother/mfc-l-color.yaml"),
    include_str!("../../../profiles/printers/canon/i-sensys-mf-lbp.yaml"),
    include_str!("../../../profiles/printers/canon/imagerunner-advance-dx.yaml"),
    include_str!("../../../profiles/printers/epson/workforce-enterprise.yaml"),
    include_str!("../../../profiles/printers/generic/postscript-ppd.yaml"),
    include_str!("../../../profiles/printers/hp/color-laserjet-enterprise.yaml"),
    include_str!("../../../profiles/printers/hp/laserjet-pro-color.yaml"),
    include_str!("../../../profiles/printers/konica-minolta/bizhub-c224e.yaml"),
    include_str!("../../../profiles/printers/konica-minolta/bizhub-c250i.yaml"),
    include_str!("../../../profiles/printers/konica-minolta/bizhub-c258.yaml"),
    include_str!("../../../profiles/printers/kyocera/ecosys-color.yaml"),
    include_str!("../../../profiles/printers/kyocera/taskalfa-ci.yaml"),
    include_str!("../../../profiles/printers/ricoh/im-c-series.yaml"),
    include_str!("../../../profiles/printers/xerox/altalink-c8100.yaml"),
    include_str!("../../../profiles/printers/xerox/versalink-c7000.yaml"),
];

pub fn builtin_catalog() -> Vec<PrinterModelSpec> {
    let mut list: Vec<PrinterModelSpec> = BUNDLED_PROFILES
        .iter()
        .filter_map(|raw| parse_printer_profile_yaml(raw).ok())
        .collect();
    list.sort_by(|a, b| a.vendor.cmp(&b.vendor).then_with(|| a.family.cmp(&b.family)));
    list
}

pub fn load_merged_catalog(extra_dir: Option<&Path>) -> Vec<PrinterModelSpec> {
    let mut by_id: BTreeMap<String, PrinterModelSpec> = builtin_catalog()
        .into_iter()
        .map(|p| (p.id.clone(), p))
        .collect();
    if let Some(dir) = extra_dir
        && let Ok(extra) = load_catalog_from_dir(dir)
    {
        for spec in extra {
            by_id.insert(spec.id.clone(), spec);
        }
    }
    by_id.into_values().collect()
}

pub fn match_model_by_snmp<'a>(
    catalog: &'a [PrinterModelSpec],
    model_or_descr: &str,
) -> Option<&'a PrinterModelSpec> {
    let hay = model_or_descr.to_ascii_lowercase();
    if hay.trim().is_empty() {
        return None;
    }
    for spec in catalog {
        if spec.status == SupportTier::Generic {
            continue;
        }
        if spec.match_patterns.iter().any(|p| !p.is_empty() && hay.contains(&p.to_ascii_lowercase()))
            || spec.models.iter().any(|m| hay.contains(&m.to_ascii_lowercase()))
        {
            return Some(spec);
        }
    }
    None
}

fn default_raw_port() -> u16 { 9100 }
fn default_true() -> bool { true }
fn default_paper_size() -> String { "A3".to_string() }

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use super::*;

    #[test]
    fn all_bundled_profiles_parse_and_have_unique_ids() {
        let mut seen = BTreeSet::new();
        for raw in BUNDLED_PROFILES {
            let spec = parse_printer_profile_yaml(raw).expect("profilo YAML valido");
            assert!(seen.insert(spec.id.clone()), "id duplicato: {}", spec.id);
        }
        assert_eq!(seen.len(), BUNDLED_PROFILES.len());
    }

    #[test]
    fn snmp_matching_finds_expected_families() {
        let cat = builtin_catalog();
        let km = match_model_by_snmp(&cat, "KONICA MINOLTA bizhub C224e").unwrap();
        assert_eq!(km.id, "konica-minolta/bizhub-c224e");
        assert!(km.snmp_counter_oids().is_some());
        assert_eq!(match_model_by_snmp(&cat, "RICOH IM C3000").unwrap().id, "ricoh/im-c-series");
        assert_eq!(match_model_by_snmp(&cat, "Canon iR-ADV C3826i").unwrap().id, "canon/imagerunner-advance-dx");
        assert_eq!(match_model_by_snmp(&cat, "KYOCERA TASKalfa 3554ci").unwrap().id, "kyocera/taskalfa-ci");
        assert_eq!(match_model_by_snmp(&cat, "Brother MFC-L8900CDW series").unwrap().id, "brother/mfc-l-color");
        assert_eq!(match_model_by_snmp(&cat, "HP Color LaserJet Enterprise M751").unwrap().id, "hp/color-laserjet-enterprise");
        assert_eq!(match_model_by_snmp(&cat, "HP Color LaserJet Pro MFP M479fdw").unwrap().id, "hp/laserjet-pro-color");
        assert_eq!(match_model_by_snmp(&cat, "EPSON WorkForce Enterprise AM-C5000").unwrap().id, "epson/workforce-enterprise");
        assert_eq!(match_model_by_snmp(&cat, "KYOCERA ECOSYS PA3500cx").unwrap().id, "kyocera/ecosys-color");
        assert_eq!(match_model_by_snmp(&cat, "Canon i-SENSYS MF754Cdw").unwrap().id, "canon/i-sensys-mf-lbp");
        assert_eq!(match_model_by_snmp(&cat, "Xerox AltaLink C8145").unwrap().id, "xerox/altalink-c8100");
    }
}