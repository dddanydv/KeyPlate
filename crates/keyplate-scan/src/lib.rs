pub mod escl;
pub mod pdf;
pub mod session;
pub mod wsd;

pub use escl::{get_escl_capabilities, probe_escl, scan_escl};
pub use pdf::build_multipage_pdf_from_jpegs;
pub use session::{ScanColorMode, ScanFormat, ScanPaperSize, ScanRequest, ScanSource, ScannedPage};
pub use wsd::{
    ScanError, ScannerCapabilities, WsdDeviceInfo, WsdProbeMatch, discover_wsd,
    fetch_device_metadata, get_scanner_capabilities, scan_wsd, validate_scan_request,
};
