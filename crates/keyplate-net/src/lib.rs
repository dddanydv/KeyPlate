pub mod discovery;
pub mod ipp;
pub mod raw9100;
pub mod snmp;

pub use discovery::{
    DiscoveredPrinter, DiscoveredSpooler, detect_local_ipv4_prefix, discover_printers,
    discover_spoolers,
};
pub use ipp::{
    IppError, IppPrintOptions, IppPrintResult, IppPrinterCapabilities, normalize_ipp_path,
    paper_keyword_to_ipp_media, probe_ipp_printer, send_ipp_print_job,
};
pub use raw9100::{NetError, send_raw_job};
pub use snmp::{
    InputTrayInfo, KmCounters, OutputTrayInfo, PrinterAlert, PrinterIdentity, PrinterTelemetry,
    SnmpError, SupplyInfo, fetch_printer_identity, fetch_printer_telemetry,
};
