use std::collections::HashMap;
use std::io::{self, Write};
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use keyplate_color::{
    ColorPipelineConfig, Intent, SourceSpace, convert_image_file_to_cmyk, discover_system_profiles,
    inspect_icc_file, softproof_image_to_png,
};
use keyplate_core::{JobHistory, KeyplateConfig, KeyplateEngine};
use keyplate_doc::{
    FitMode, Orientation, PaperSize, PdfColorMode, PdfDirectOptions, PdfDuplex, PrintImageOptions,
    build_pdf_direct_job, inspect_pdf_file, prepare_image_postscript,
};
use keyplate_job::{build_ppd_setup, generate_diagnostic_ps, wrap_postscript_job};
use keyplate_net::{discover_printers, fetch_printer_telemetry, probe_ipp_printer, send_raw_job};
use keyplate_ppd::parse_ppd_file;
use keyplate_scan::{
    ScanColorMode, ScanFormat, ScanPaperSize, ScanRequest, ScanSource,
    build_multipage_pdf_from_jpegs, discover_wsd, escl, fetch_device_metadata,
    get_scanner_capabilities, scan_wsd, validate_scan_request,
};

#[derive(Clone, Copy, ValueEnum)]
enum CliScanSource {
    Platen,
    Adf,
    AdfDuplex,
    PlatenDuplex,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliScanColor {
    Color,
    Gray,
    Bw,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliScanFormat {
    Jpg,
    Pdf,
    Tiff,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliScanPaper {
    A4,
    A3,
    A5,
    Letter,
    Auto,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliIntent {
    Perceptual,
    Relative,
    Saturation,
    Absolute,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliPrintPaper {
    A4,
    A3,
    Sra3,
    A5,
    Letter,
    Legal,
    Tabloid,
    SuperB,
    Statement,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliFitMode {
    Fit,
    Fill,
    Actual,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliOrientation {
    Auto,
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliPdfDuplex {
    Off,
    LongEdge,
    ShortEdge,
}

#[derive(Parser)]
#[command(
    name = "keyplate",
    about = "Keyplate — Open-source RIP & print/scan engine"
)]
struct Cli {
    /// Attiva i log dettagliati (tracing INFO)
    #[arg(short, long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Crea un file keyplate.toml iniziale con profilo Bizhub C224e e preset pronti
    ProfileInit {
        /// Percorso di uscita del file TOML
        #[arg(short, long, default_value = "keyplate.toml")]
        out: PathBuf,
    },

    /// Mostra stampanti e preset configurati dentro keyplate.toml
    ProfileShow {
        /// File di configurazione TOML
        #[arg(short, long, default_value = "keyplate.toml")]
        config: PathBuf,
    },

    /// Stampa un'immagine o un PDF usando un preset salvato in keyplate.toml
    RunPrint {
        /// File da stampare (.pdf, .jpg, .png, .tif, .webp)
        input: PathBuf,
        /// ID del preset (es. foto-patinata, carta-normale, pdf-duplex-bn, pdf-colore)
        #[arg(long)]
        preset: String,
        /// ID stampante (se omesso usa default_printer)
        #[arg(long)]
        printer: Option<String>,
        /// File di configurazione TOML
        #[arg(long, default_value = "keyplate.toml")]
        config: PathBuf,
        /// Numero di copie
        #[arg(long, default_value_t = 1)]
        copies: u32,
        /// Prepara e valida il job senza inviarlo alla stampante
        #[arg(long)]
        dry_run: bool,
        /// Salva il job generato (.ps o .pjl) su disco
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Avvia una scansione usando un preset salvato in keyplate.toml
    RunScan {
        /// ID del preset di scansione (es. adf-duplex-pdf, vetro-foto-600)
        #[arg(long)]
        preset: String,
        /// ID stampante (se omesso usa default_printer)
        #[arg(long)]
        printer: Option<String>,
        /// File di configurazione TOML
        #[arg(long, default_value = "keyplate.toml")]
        config: PathBuf,
        /// Nome base del file di uscita
        #[arg(short, long, default_value = "scansione")]
        out: PathBuf,
    },

    /// Mostra la cronologia degli ultimi job eseguiti tramite preset
    History {
        /// File cronologia TOML
        #[arg(long, default_value = "keyplate-history.toml")]
        file: PathBuf,
        /// Numero massimo di righe da mostrare
        #[arg(long, default_value_t = 15)]
        limit: usize,
    },

    /// Elenca tutti i profili ICC/ICM installati sul sistema e nella cartella ./profiles
    IccList {
        /// Cartella aggiuntiva da scansionare (default: ./profiles)
        #[arg(long, default_value = "profiles")]
        dir: PathBuf,
    },

    /// Analizza in dettaglio un file profilo .icc / .icm
    IccInspect {
        /// Percorso del file .icc o .icm
        profile: PathBuf,
    },

    /// Converte un'immagine in CMYK (ICC o GCR), calcola la copertura toner e genera un soft-proof PNG
    ColorProof {
        /// Immagine sorgente (PNG, JPEG, TIFF, BMP)
        input: PathBuf,
        /// Profilo ICC CMYK di destinazione (opzionale: se omesso usa GCR calibrato)
        #[arg(long)]
        cmyk_icc: Option<PathBuf>,
        /// Spazio colore sorgente: srgb o p3 (default: srgb)
        #[arg(long, default_value = "srgb")]
        src_space: String,
        /// Rendering intent: perceptual, relative, saturation, absolute
        #[arg(long, value_enum, default_value_t = CliIntent::Relative)]
        intent: CliIntent,
        /// Mantiene tutti i grigi neutri su solo canale K
        #[arg(long)]
        pure_gray: bool,
        /// Limite massimo copertura totale toner (TAC %, default 300)
        #[arg(long, default_value_t = 300)]
        tac_limit: u16,
        /// Salva l'anteprima soft-proof sRGB in un file PNG
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Evidenzia in magenta neon nel soft-proof i pixel oltre questa soglia TAC (es. 300)
        #[arg(long)]
        warn_tac: Option<u16>,
    },

    /// Scopre automaticamente le stampanti di rete (porta 9100 + SNMP)
    Discover {
        /// Sottorete da scansionare (es. 192.168.1; se omessa viene rilevata in automatico)
        #[arg(long)]
        subnet: Option<String>,
        /// Community SNMP (default: public)
        #[arg(long, default_value = "public")]
        community: String,
    },

    /// Verifica supporto driverless IPP Everywhere / AirPrint su una stampante di rete
    IppProbe {
        /// IP o hostname della stampante (es. 192.168.1.252)
        #[arg(long)]
        ip: String,
        /// Porta IPP (default 631)
        #[arg(long, default_value_t = 631)]
        port: u16,
        /// Path endpoint opzionale (es. /ipp/print)
        #[arg(long)]
        path: Option<String>,
    },

    /// Legge in tempo reale via SNMP stato, toner, consumabili, cassetti, contatori e avvisi
    Status {
        /// IP della stampante (es. 192.168.1.252)
        #[arg(long)]
        ip: String,
        /// Community SNMP (default: public)
        #[arg(long, default_value = "public")]
        community: String,
        /// Stampa l'output in formato JSON completo
        #[arg(long)]
        json: bool,
    },

    /// Analizza un file .PPD e mostra opzioni, cassetti, supporti e vincoli hardware
    Inspect {
        ppd: PathBuf,
        #[arg(short, long)]
        option: Option<String>,
    },

    /// Stress-test automatico su tutti i file .ppd in una cartella (parsing, vincoli e job PostScript)
    PpdAudit {
        /// Cartella da scansionare ricorsivamente (default: tests/ppd-lab)
        #[arg(default_value = "tests/ppd-lab")]
        dir: PathBuf,
        /// Numero massimo di errori dettagliati da stampare
        #[arg(long, default_value_t = 20)]
        max_errors: usize,
    },

    /// Stampa un'immagine (PNG/JPEG/TIFF) convertita in CMYK ICC in PostScript Level 3 con opzioni PPD
    PrintImage {
        /// Immagine da stampare
        input: PathBuf,
        /// File .PPD della stampante (es. profiles/C224e.ppd)
        #[arg(long)]
        ppd: PathBuf,
        /// IP della stampante (omesso se usi --out per salvare solo il job .ps)
        #[arg(long)]
        ip: Option<String>,
        /// Porta RAW TCP (default 9100)
        #[arg(long, default_value_t = 9100)]
        port: u16,
        /// Profilo ICC CMYK di destinazione (es. CoatedFOGRA39.icc)
        #[arg(long)]
        cmyk_icc: Option<PathBuf>,
        /// Spazio colore sorgente: srgb o p3 (default: srgb)
        #[arg(long, default_value = "srgb")]
        src_space: String,
        /// Rendering intent ICC
        #[arg(long, value_enum, default_value_t = CliIntent::Perceptual)]
        intent: CliIntent,
        /// Formato carta (imposta anche *PageSize nel PPD se non specificato con -o)
        #[arg(long, value_enum, default_value_t = CliPrintPaper::A4)]
        paper: CliPrintPaper,
        /// Adattamento al foglio: fit, fill, actual
        #[arg(long, value_enum, default_value_t = CliFitMode::Fit)]
        fit: CliFitMode,
        /// Orientamento: auto, portrait, landscape
        #[arg(long, value_enum, default_value_t = CliOrientation::Auto)]
        orientation: CliOrientation,
        /// Margine per lato in millimetri (default 5 mm)
        #[arg(long, default_value_t = 5.0)]
        margin_mm: f64,
        /// Numero copie (default 1)
        #[arg(long, default_value_t = 1)]
        copies: u32,
        /// DPI massimi effettivi inviati alla stampante (default 300; 0 = nessun ridimensionamento)
        #[arg(long, default_value_t = 300)]
        max_dpi: u32,
        /// Limite copertura totale toner TAC % (default 300)
        #[arg(long, default_value_t = 300)]
        tac_limit: u16,
        /// Mantiene tutti i grigi neutri su solo canale K
        #[arg(long)]
        pure_gray: bool,
        /// Opzioni PPD extra (es. -o MediaType=Thick1 -o InputSlot=Tray1)
        #[arg(short = 'o', long = "opt")]
        options: Vec<String>,
        /// Ignora eventuali conflitti UIConstraints del PPD
        #[arg(long)]
        force: bool,
        /// Salva il job PostScript/PJL generato su disco
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Analizza e stampa un PDF vettoriale multipagina via PJL PDF Direct sulla porta 9100
    PrintPdf {
        /// File PDF da stampare
        input: PathBuf,
        /// IP della stampante (omesso se usi --dry-run o --out)
        #[arg(long)]
        ip: Option<String>,
        /// Porta RAW TCP (default 9100)
        #[arg(long, default_value_t = 9100)]
        port: u16,
        /// Numero copie (default 1)
        #[arg(long, default_value_t = 1)]
        copies: u32,
        /// Fronte/retro: off, long-edge, short-edge
        #[arg(long, value_enum, default_value_t = CliPdfDuplex::Off)]
        duplex: CliPdfDuplex,
        /// Stampa in scala di grigi invece che a colori
        #[arg(long)]
        grayscale: bool,
        /// Mostra solo l'analisi del PDF senza inviarlo alla stampante
        #[arg(long)]
        dry_run: bool,
        /// Salva il job PJL+PDF su disco
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Genera e invia una pagina di test CMYK con le opzioni del PPD sulla porta 9100
    TestPage {
        ppd: PathBuf,
        #[arg(long)]
        ip: Option<String>,
        #[arg(long, default_value_t = 9100)]
        port: u16,
        #[arg(short = 'o', long = "opt")]
        options: Vec<String>,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Cerca lo scanner via WSD (DPWS) ed eSCL e mostra capacità (DPI, Vetro, ADF, Duplex)
    ScanProbe {
        /// IP della multifunzione (opzionale: se omesso cerca in tutta la LAN)
        #[arg(long)]
        ip: Option<IpAddr>,
        /// Salva l'XML grezzo delle capacità WSD per debug
        #[arg(long)]
        save_xml: Option<PathBuf>,
    },

    /// Acquisisce una scansione dalla multifunzione e salva i file in locale
    Scan {
        /// IP della multifunzione (es. 192.168.1.252)
        #[arg(long)]
        ip: IpAddr,
        /// Sorgente: platen (vetro), adf, adf-duplex, platen-duplex (guidato da vetro)
        #[arg(long, value_enum, default_value_t = CliScanSource::Platen)]
        source: CliScanSource,
        /// Risoluzione in DPI (200, 300, 400, 600)
        #[arg(long, default_value_t = 300)]
        dpi: u32,
        /// Modalità colore: color, gray, bw
        #[arg(long, value_enum, default_value_t = CliScanColor::Color)]
        color: CliScanColor,
        /// Formato file: jpg, pdf, tiff
        #[arg(long, value_enum, default_value_t = CliScanFormat::Jpg)]
        format: CliScanFormat,
        /// Formato pagina: a4, a3, a5, letter, auto
        #[arg(long, value_enum, default_value_t = CliScanPaper::A4)]
        paper: CliScanPaper,
        /// Luminosità (-1000..1000, default 0)
        #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
        brightness: i32,
        /// Contrasto (-1000..1000, default 0)
        #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
        contrast: i32,
        /// Unisce tutte le pagine acquisite in un unico file PDF multipagina
        #[arg(long)]
        merge_pdf: bool,
        /// Nome base del file di uscita (es. scansione -> scansione.jpg o scansione_pag01.jpg)
        #[arg(short, long, default_value = "scansione")]
        out: PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    let log_level = if cli.verbose {
        tracing::Level::INFO
    } else {
        tracing::Level::WARN
    };
    let _ = tracing_subscriber::fmt()
        .with_max_level(log_level)
        .with_target(false)
        .try_init();

    match cli.command {
        Commands::ProfileInit { out } => {
            let cfg = KeyplateConfig::bizhub_c224e_starter();
            cfg.save(&out)?;
            println!("Configurazione iniziale salvata in: {}", out.display());
            println!(
                "Stampanti: {} | Preset stampa: {} | Preset scansione: {}",
                cfg.printers.len(),
                cfg.print_presets.len(),
                cfg.scan_presets.len()
            );
        }

        Commands::ProfileShow { config } => {
            let cfg = KeyplateConfig::load(&config)?;
            println!(
                "Configurazione: {} (default: {})\n",
                config.display(),
                cfg.default_printer
            );
            println!("--- Stampanti ---");
            for p in &cfg.printers {
                let mark = if p.id == cfg.default_printer {
                    "*"
                } else {
                    " "
                };
                println!(
                    " {mark} [{:<10}] {} ({}:{}) | PPD: {}",
                    p.id,
                    p.name,
                    p.ip,
                    p.raw_port,
                    p.ppd_path.display()
                );
            }
            println!("\n--- Preset Stampa ---");
            for pr in &cfg.print_presets {
                println!("  - {:<16} | {}", pr.id, pr.label);
            }
            println!("\n--- Preset Scansione ---");
            for sc in &cfg.scan_presets {
                println!("  - {:<16} | {}", sc.id, sc.label);
            }
        }

        Commands::RunPrint {
            input,
            preset,
            printer,
            config,
            copies,
            dry_run,
            out,
        } => {
            let engine = KeyplateEngine::from_config_file(
                &config,
                Some(PathBuf::from("keyplate-history.toml")),
            )?;
            let is_pdf = input
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));

            if is_pdf {
                let rep = engine
                    .print_pdf_with_preset(
                        &input,
                        printer.as_deref(),
                        &preset,
                        copies,
                        dry_run,
                        out.as_deref(),
                    )
                    .await?;
                println!("Stampante : {}", rep.printer_name);
                println!("Preset    : {}", rep.preset_label);
                println!(
                    "PDF       : v{} | {} pagine | job {} KB",
                    rep.pdf_info.version,
                    rep.pdf_info.page_count,
                    rep.job_bytes / 1024
                );
                println!(
                    "Stato     : {}",
                    if rep.sent_to_printer {
                        "inviato alla stampante"
                    } else {
                        "dry-run completato (nessun invio)"
                    }
                );
            } else {
                let rep = engine
                    .print_image_with_preset(
                        &input,
                        printer.as_deref(),
                        &preset,
                        copies,
                        dry_run,
                        out.as_deref(),
                    )
                    .await?;
                println!("Stampante : {}", rep.printer_name);
                println!("Preset    : {}", rep.preset_label);
                println!(
                    "Immagine  : {}x{} -> {}x{} px (rot90: {})",
                    rep.source_dims.0,
                    rep.source_dims.1,
                    rep.printed_dims.0,
                    rep.printed_dims.1,
                    rep.rotated_90
                );
                println!(
                    "CMYK      : C={:.1}% M={:.1}% Y={:.1}% K={:.1}% | TAC max={:.1}%",
                    rep.color_stats.avg_c_pct,
                    rep.color_stats.avg_m_pct,
                    rep.color_stats.avg_y_pct,
                    rep.color_stats.avg_k_pct,
                    rep.color_stats.max_tac_pct
                );
                println!(
                    "Job       : {} KB (CMYK compresso {} KB) — {}",
                    rep.job_bytes / 1024,
                    rep.compressed_cmyk_bytes / 1024,
                    if rep.sent_to_printer {
                        "inviato alla stampante"
                    } else {
                        "dry-run completato (nessun invio)"
                    }
                );
            }
        }

        Commands::RunScan {
            preset,
            printer,
            config,
            out,
        } => {
            let engine = KeyplateEngine::from_config_file(
                &config,
                Some(PathBuf::from("keyplate-history.toml")),
            )?;
            let rep = engine
                .scan_with_preset(printer.as_deref(), &preset, &out)
                .await?;
            println!("Stampante : {}", rep.printer_name);
            println!("Preset    : {}", rep.preset_label);
            println!(
                "Acquisite : {} pagine ({} KB)",
                rep.pages_count,
                rep.total_bytes / 1024
            );
            for f in &rep.saved_files {
                println!("  -> {}", f.display());
            }
        }

        Commands::History { file, limit } => {
            let hist = JobHistory::load_or_empty(&file)?;
            if hist.records.is_empty() {
                println!("Cronologia vuota ({}).", file.display());
                return Ok(());
            }
            println!("Ultimi job registrati ({}):\n", hist.records.len());
            for rec in hist.records.iter().rev().take(limit) {
                println!(
                    "  [{}] {:<16} | {:<10} | preset: {:<15} | {} ({} KB) — {}",
                    rec.status,
                    rec.kind.to_string(),
                    rec.printer_id,
                    rec.preset_id,
                    rec.target,
                    rec.bytes / 1024,
                    rec.summary
                );
            }
        }

        Commands::IccList { dir } => {
            let profiles = discover_system_profiles(&[dir]);
            if profiles.is_empty() {
                println!("Nessun profilo ICC/ICM trovato.");
                return Ok(());
            }
            println!("Trovati {} profili ICC/ICM:\n", profiles.len());
            for p in profiles {
                let desc = p.description.as_deref().unwrap_or("(senza descrizione)");
                let ok = if p.moxcms_supported { "OK" } else { "NO" };
                let path = p
                    .path
                    .as_ref()
                    .map(|pb| pb.display().to_string())
                    .unwrap_or_default();
                println!(
                    "  [{:<4}] [moxcms:{ok}] v{:<5} {:<36} | {path}",
                    p.color_space.to_string(),
                    p.version,
                    desc
                );
            }
        }

        Commands::IccInspect { profile } => {
            let info = inspect_icc_file(&profile)?;
            println!("File        : {}", profile.display());
            println!(
                "Descrizione : {}",
                info.description.as_deref().unwrap_or("-")
            );
            println!("Copyright   : {}", info.copyright.as_deref().unwrap_or("-"));
            println!("Versione    : ICC {}", info.version);
            println!("Classe      : {}", info.device_class);
            println!("Spazio      : {} (PCS: {})", info.color_space, info.pcs);
            println!("Intent def. : {}", info.default_intent);
            println!("Dimensione  : {} KB", info.size_bytes / 1024);
            println!(
                "moxcms      : {}",
                if info.moxcms_supported {
                    "supportato"
                } else {
                    "non supportato"
                }
            );
        }

        Commands::ColorProof {
            input,
            cmyk_icc,
            src_space,
            intent,
            pure_gray,
            tac_limit,
            out,
            warn_tac,
        } => {
            let source_space = match src_space.to_ascii_lowercase().as_str() {
                "p3" | "display-p3" => SourceSpace::DisplayP3,
                "srgb" => SourceSpace::Srgb,
                other => SourceSpace::CustomIcc(PathBuf::from(other)),
            };
            let icc_intent = match intent {
                CliIntent::Perceptual => Intent::Perceptual,
                CliIntent::Relative => Intent::RelativeColorimetric,
                CliIntent::Saturation => Intent::Saturation,
                CliIntent::Absolute => Intent::AbsoluteColorimetric,
            };

            let cfg = ColorPipelineConfig {
                source_space,
                dest_cmyk_icc: cmyk_icc,
                intent: icc_intent,
                preserve_pure_black: true,
                preserve_pure_gray: pure_gray,
                max_ink_limit_pct: Some(tac_limit),
            };

            let stats = if let Some(ref out_png) = out {
                let st = softproof_image_to_png(&input, out_png, &cfg, warn_tac)?;
                println!("Soft-proof salvato in: {}", out_png.display());
                st
            } else {
                convert_image_file_to_cmyk(&input, &cfg)?.stats()
            };

            let mode = if stats.used_icc {
                "Profilo ICC (moxcms)"
            } else {
                "Fallback GCR calibrato"
            };
            println!("Modalità    : {mode}");
            println!("Dimensioni  : {}x{} px", stats.width, stats.height);
            println!(
                "Copertura   : C={:.1}% | M={:.1}% | Y={:.1}% | K={:.1}%",
                stats.avg_c_pct, stats.avg_m_pct, stats.avg_y_pct, stats.avg_k_pct
            );
            println!(
                "Picco TAC   : {:.1}% (pixel >300%: {:.2}%)",
                stats.max_tac_pct, stats.pixels_over_300_tac_pct
            );
        }

        Commands::Discover { subnet, community } => {
            println!("Ricerca stampanti nella rete locale (porta 9100 + SNMP)...");
            let printers = discover_printers(subnet.as_deref(), &community).await?;
            if printers.is_empty() {
                println!("Nessuna stampante trovata sulla porta 9100.");
                return Ok(());
            }
            println!("Trovate {} stampanti:\n", printers.len());
            for p in printers {
                let model = p.model.as_deref().unwrap_or("Modello sconosciuto");
                let sn = p.serial_number.as_deref().unwrap_or("-");
                let snmp_tag = if p.snmp_reachable {
                    "SNMP OK"
                } else {
                    "no SNMP"
                };
                println!(
                    "  - {:<15} :{} | {} | Seriale: {} [{}]",
                    p.ip, p.port, model, sn, snmp_tag
                );
            }
        }

        Commands::IppProbe { ip, port, path } => {
            let caps = probe_ipp_printer(&ip, port, path.as_deref()).await?;
            println!("Endpoint    : {}", caps.endpoint_url);
            println!("Modello     : {}", caps.make_and_model.as_deref().unwrap_or("-"));
            println!("Nome coda   : {}", caps.printer_name.as_deref().unwrap_or("-"));
            println!("Stato       : {}", caps.state.as_deref().unwrap_or("-"));
            println!("Colore      : {} | Fronte/Retro: {}", caps.color_supported, caps.duplex_supported);
            println!("Formati     : {}", caps.document_formats.join(", "));
            if !caps.media_supported.is_empty() {
                println!(
                    "Carta ({})  : {}",
                    caps.media_supported.len(),
                    caps.media_supported.iter().take(10).cloned().collect::<Vec<_>>().join(", ")
                );
            }
        }

        Commands::Status {
            ip,
            community,
            json,
        } => {
            let t = fetch_printer_telemetry(&ip, &community, Duration::from_secs(4)).await?;

            if json {
                println!("{}", serde_json::to_string_pretty(&t)?);
                return Ok(());
            }

            println!(
                "=== {} ({}) ===",
                t.model.as_deref().unwrap_or("Stampante"),
                t.host
            );
            if let Some(ref name) = t.sys_name {
                println!("Nome rete   : {name}");
            }
            if let Some(ref sn) = t.serial_number {
                println!("Seriale     : {sn}");
            }
            if let Some(ref descr) = t.sys_descr {
                println!("Firmware    : {descr}");
            }
            if let Some(secs) = t.uptime_seconds {
                let days = secs / 86400;
                let hours = (secs % 86400) / 3600;
                let mins = (secs % 3600) / 60;
                println!("Uptime      : {days}g {hours}h {mins}m");
            }
            println!(
                "Stato       : {} | {}",
                t.device_status.as_deref().unwrap_or("?"),
                t.printer_status.as_deref().unwrap_or("?")
            );
            if !t.display_lines.is_empty() {
                println!("Display LCD : {}", t.display_lines.join(" / "));
            }

            println!("\n--- Contatori ---");
            if let Some(tot) = t.total_pages {
                println!("Totale vita : {tot} pagine");
            }
            if let Some(ref km) = t.km_counters {
                if let Some(v) = km.total_color {
                    println!("  Colore    : {v}");
                }
                if let Some(v) = km.total_mono {
                    println!("  B/N       : {v}");
                }
                if let Some(v) = km.print_total {
                    println!("  Stampe    : {v}");
                }
                if let Some(v) = km.copy_total {
                    println!("  Copie     : {v}");
                }
                if let Some(v) = km.scan_total {
                    println!("  Scansioni : {v}");
                }
            }

            if !t.supplies.is_empty() {
                println!("\n--- Toner e Consumabili ({}) ---", t.supplies.len());
                for s in &t.supplies {
                    let bar = match s.percent {
                        Some(p) => {
                            let filled = (p as usize) / 10;
                            format!(
                                "[{}{}] {:>3}%",
                                "#".repeat(filled),
                                "-".repeat(10 - filled),
                                p
                            )
                        }
                        None => format!("{:<17}", s.status_label),
                    };
                    let color_tag = s
                        .color
                        .as_deref()
                        .map(|c| format!(" ({c})"))
                        .unwrap_or_default();
                    println!("  {bar}  {}{color_tag} [{}]", s.name, s.supply_type);
                }
            }

            if !t.input_trays.is_empty() {
                println!("\n--- Cassetti Carta ({}) ---", t.input_trays.len());
                for tr in &t.input_trays {
                    let size = match (&tr.paper_size_guess, tr.width_mm, tr.height_mm) {
                        (Some(fmt), Some(w), Some(h)) => format!("{fmt} ({w}x{h} mm)"),
                        (None, Some(w), Some(h)) => format!("{w}x{h} mm"),
                        _ => "dim. N/D".to_string(),
                    };
                    let media = tr.media_name.as_deref().unwrap_or("-");
                    println!(
                        "  - {:<16} | {:<18} | {:<10} | livello: {}",
                        tr.name, size, media, tr.status_label
                    );
                }
            }

            if !t.output_trays.is_empty() {
                println!("\n--- Vassoi Uscita ({}) ---", t.output_trays.len());
                for o in &t.output_trays {
                    println!(
                        "  - {:<16} | cap. max: {} fogli | residua: {}",
                        o.name, o.max_capacity, o.remaining_label
                    );
                }
            }

            if !t.alerts.is_empty() {
                println!("\n--- Avvisi Attivi ({}) ---", t.alerts.len());
                for a in &t.alerts {
                    println!("  [{}] {}", a.severity, a.description);
                }
            } else {
                println!("\n--- Avvisi Attivi: nessuno ---");
            }
        }

        Commands::PpdAudit { dir, max_errors } => {
            fn collect_ppds(root: &std::path::Path, out: &mut Vec<PathBuf>) {
                let Ok(entries) = std::fs::read_dir(root) else {
                    return;
                };
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        collect_ppds(&p, out);
                    } else if p
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("ppd"))
                    {
                        out.push(p);
                    }
                }
            }

            let mut files = Vec::new();
            collect_ppds(&dir, &mut files);
            files.sort();
            if files.is_empty() {
                bail!("nessun file .ppd trovato in {}", dir.display());
            }

            let mut total_ok = 0usize;
            let mut total_def_conflicts = 0usize;
            let mut total_ps_ok = 0usize;
            let mut failures: Vec<(PathBuf, String)> = Vec::new();
            let mut by_vendor: std::collections::BTreeMap<String, (usize, usize, usize)> =
                std::collections::BTreeMap::new();

            for path in &files {
                let folder_vendor = path
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    .unwrap_or("Unknown")
                    .to_string();

                match parse_ppd_file(path) {
                    Ok(doc) => {
                        total_ok += 1;
                        let vendor = doc
                            .manufacturer
                            .clone()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(folder_vendor);
                        let entry = by_vendor.entry(vendor).or_insert((0, 0, 0));
                        entry.0 += 1;
                        entry.1 += 1;

                        let empty_sel = HashMap::new();
                        let built = match build_ppd_setup(&doc, &empty_sel, false) {
                            Ok(b) => Ok(b),
                            Err(_) => {
                                total_def_conflicts += 1;
                                build_ppd_setup(&doc, &empty_sel, true)
                            }
                        };

                        match built {
                            Ok(b) => {
                                let name = doc.model_name.as_deref().unwrap_or("Audit Printer");
                                let ps = generate_diagnostic_ps(name, &b.setup_ps, &b.resolved_summary);
                                let wrapped = wrap_postscript_job("Keyplate Audit", ps.as_bytes());
                                if wrapped.len() > 200 {
                                    total_ps_ok += 1;
                                }
                            }
                            Err(e) => {
                                entry.2 += 1;
                                failures.push((path.clone(), format!("setup PS fallito: {e}")));
                            }
                        }
                    }
                    Err(e) => {
                        let entry = by_vendor.entry(folder_vendor).or_insert((0, 0, 0));
                        entry.0 += 1;
                        entry.2 += 1;
                        failures.push((path.clone(), e.to_string()));
                    }
                }
            }

            println!("=== KEYPLATE PPD LAB AUDIT ({}) ===", dir.display());
            println!("File .ppd scansionati   : {}", files.len());
            println!("Parsing OK              : {total_ok} / {}", files.len());
            println!("Job PostScript generati : {total_ps_ok} / {total_ok}");
            println!("Conflitti nei default   : {total_def_conflicts} (risolti con fallback)");
            println!("Errori                  : {}\n", failures.len());

            println!("{:<26} {:>6} {:>6} {:>6}", "PRODUTTORE", "TOT", "OK", "ERR");
            println!("{}", "-".repeat(48));
            for (vendor, (tot, ok, err)) in &by_vendor {
                println!("{:<26} {:>6} {:>6} {:>6}", vendor, tot, ok, err);
            }

            if !failures.is_empty() {
                println!("\nPrimi errori (max {max_errors}):");
                for (p, msg) in failures.iter().take(max_errors) {
                    println!("  - {} => {msg}", p.display());
                }
            }
        }

        Commands::Inspect { ppd, option } => {
            let doc = parse_ppd_file(&ppd)?;

            if let Some(opt_name) = option {
                match doc.find_option(&opt_name) {
                    Some(opt) => {
                        println!(
                            "Opzione: {} ({}) | Tipo: {:?} | Ordine: {} | Default: {}",
                            opt.keyword,
                            opt.translation,
                            opt.ui_type,
                            opt.order_dependency,
                            opt.default_choice.as_deref().unwrap_or("-")
                        );
                        println!("Scelte ({}):", opt.choices.len());
                        for ch in &opt.choices {
                            let preview = ch.invocation_code.replace('\n', " ");
                            println!(
                                "  - {:<24} {:<30} => {}",
                                ch.keyword, ch.translation, preview
                            );
                        }
                    }
                    None => println!("Opzione '{opt_name}' non trovata nel PPD."),
                }
            } else {
                println!(
                    "Stampante: {} — {}",
                    doc.manufacturer.as_deref().unwrap_or("?"),
                    doc.model_name.as_deref().unwrap_or("?")
                );
                println!(
                    "Colore: {} | Spazio default: {} | Risoluzione: {} | PS Level: {}",
                    doc.color_device,
                    doc.default_color_space.as_deref().unwrap_or("?"),
                    doc.default_resolution.as_deref().unwrap_or("?"),
                    doc.language_level
                        .map_or("?".to_string(), |l| l.to_string())
                );
                println!(
                    "Opzioni trovate: {} | Vincoli UIConstraints: {}\n",
                    doc.options.len(),
                    doc.constraints.len()
                );

                for opt in &doc.options {
                    let tag = if opt.is_jcl { "[PJL]" } else { "[PS] " };
                    let group = opt.group.as_deref().unwrap_or("Generale");
                    println!(
                        "{tag} {:<24} ({:<28}) | {:>2} scelte | ord {:>4.0} | default: {:<14} | {}",
                        opt.keyword,
                        opt.translation,
                        opt.choices.len(),
                        opt.order_dependency,
                        opt.default_choice.as_deref().unwrap_or("-"),
                        group
                    );
                }
            }
        }

        Commands::PrintImage {
            input,
            ppd,
            ip,
            port,
            cmyk_icc,
            src_space,
            intent,
            paper,
            fit,
            orientation,
            margin_mm,
            copies,
            max_dpi,
            tac_limit,
            pure_gray,
            options,
            force,
            out,
        } => {
            let doc = parse_ppd_file(&ppd)?;

            let doc_paper = match paper {
                CliPrintPaper::A4 => PaperSize::A4,
                CliPrintPaper::A3 => PaperSize::A3,
                CliPrintPaper::Sra3 => PaperSize::Sra3,
                CliPrintPaper::A5 => PaperSize::A5,
                CliPrintPaper::Letter => PaperSize::Letter,
                CliPrintPaper::Legal => PaperSize::Legal,
                CliPrintPaper::Tabloid => PaperSize::Tabloid,
                CliPrintPaper::SuperB => PaperSize::SuperB,
                CliPrintPaper::Statement => PaperSize::Statement,
            };

            let mut selected = HashMap::new();
            if let Some(kw) = doc_paper.ppd_keyword() {
                selected.insert("PageSize".to_string(), kw.to_string());
            }
            for pair in options {
                let Some((k, v)) = pair.split_once('=') else {
                    bail!("formato opzione non valido '{pair}': usa Chiave=Valore");
                };
                selected.insert(k.trim().to_string(), v.trim().to_string());
            }

            let built = match build_ppd_setup(&doc, &selected, force) {
                Ok(b) => b,
                Err(err) => {
                    let conflicts = keyplate_ppd::validate_selection(&doc, &selected);
                    for c in conflicts {
                        eprintln!(
                            "Conflitto: *{} {} incompatibile con *{} {}",
                            c.constraint.option1, c.selected1, c.constraint.option2, c.selected2
                        );
                    }
                    return Err(err.into());
                }
            };

            let source_space = match src_space.to_ascii_lowercase().as_str() {
                "p3" | "display-p3" => SourceSpace::DisplayP3,
                "srgb" => SourceSpace::Srgb,
                other => SourceSpace::CustomIcc(PathBuf::from(other)),
            };
            let icc_intent = match intent {
                CliIntent::Perceptual => Intent::Perceptual,
                CliIntent::Relative => Intent::RelativeColorimetric,
                CliIntent::Saturation => Intent::Saturation,
                CliIntent::Absolute => Intent::AbsoluteColorimetric,
            };
            let doc_fit = match fit {
                CliFitMode::Fit => FitMode::Fit,
                CliFitMode::Fill => FitMode::Fill,
                CliFitMode::Actual => FitMode::ActualSize {
                    source_dpi: max_dpi.max(72),
                },
            };
            let doc_orient = match orientation {
                CliOrientation::Auto => Orientation::Auto,
                CliOrientation::Portrait => Orientation::Portrait,
                CliOrientation::Landscape => Orientation::Landscape,
            };

            let print_opts = PrintImageOptions {
                paper: doc_paper,
                fit: doc_fit,
                orientation: doc_orient,
                margin_mm,
                copies,
                max_dpi,
                color: ColorPipelineConfig {
                    source_space,
                    dest_cmyk_icc: cmyk_icc,
                    intent: icc_intent,
                    preserve_pure_black: true,
                    preserve_pure_gray: pure_gray,
                    max_ink_limit_pct: Some(tac_limit),
                },
                ..Default::default()
            };

            println!("Preparazione immagine '{}'...", input.display());
            let prepared = prepare_image_postscript(&input, &built.setup_ps, &print_opts)?;
            let job_title = input
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Keyplate Image");
            let job_bytes = wrap_postscript_job(job_title, &prepared.ps_bytes);

            let mode = if prepared.color_stats.used_icc {
                "Profilo ICC (moxcms)"
            } else {
                "Fallback GCR calibrato"
            };
            println!("Modalità colore : {mode}");
            println!(
                "Risoluzione     : {}x{} px -> {}x{} px (ruotata 90°: {})",
                prepared.source_width,
                prepared.source_height,
                prepared.printed_width,
                prepared.printed_height,
                prepared.rotated_90
            );
            println!(
                "Copertura toner : C={:.1}% | M={:.1}% | Y={:.1}% | K={:.1}% | Picco TAC={:.1}%",
                prepared.color_stats.avg_c_pct,
                prepared.color_stats.avg_m_pct,
                prepared.color_stats.avg_y_pct,
                prepared.color_stats.avg_k_pct,
                prepared.color_stats.max_tac_pct
            );
            println!(
                "Dimensione job  : {} KB (stream CMYK compresso: {} KB)",
                job_bytes.len() / 1024,
                prepared.compressed_cmyk_bytes / 1024
            );

            if let Some(out_path) = out {
                std::fs::write(&out_path, &job_bytes)?;
                println!("Job salvato in  : {}", out_path.display());
            }

            if let Some(host) = ip {
                println!("Invio {} KB a {host}:{port}...", job_bytes.len() / 1024);
                let sent = send_raw_job(&host, port, &job_bytes).await?;
                println!("Fatto! Inviati {sent} byte alla stampante.");
            } else {
                println!("Nessun --ip indicato: job preparato in locale senza invio.");
            }
        }

        Commands::PrintPdf {
            input,
            ip,
            port,
            copies,
            duplex,
            grayscale,
            dry_run,
            out,
        } => {
            let (pdf_bytes, info) = inspect_pdf_file(&input)?;
            println!("File PDF        : {}", input.display());
            println!("Versione        : PDF {}", info.version);
            println!("Pagine          : {}", info.page_count);
            if let Some((w, h)) = info.first_page_mm {
                println!("Prima pagina    : {:.0}x{:.0} mm", w, h);
            }
            println!("Crittografato   : {}", info.encrypted);
            println!("Dimensione      : {} KB", info.size_bytes / 1024);

            if dry_run {
                return Ok(());
            }

            let opts = PdfDirectOptions {
                copies,
                duplex: match duplex {
                    CliPdfDuplex::Off => PdfDuplex::Off,
                    CliPdfDuplex::LongEdge => PdfDuplex::LongEdge,
                    CliPdfDuplex::ShortEdge => PdfDuplex::ShortEdge,
                },
                color: if grayscale {
                    PdfColorMode::Grayscale
                } else {
                    PdfColorMode::Color
                },
                job_name: input
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_string),
                ..Default::default()
            };

            let job_bytes = build_pdf_direct_job(&pdf_bytes, &opts)?;

            if let Some(out_path) = out {
                std::fs::write(&out_path, &job_bytes)?;
                println!(
                    "Job PDF salvato : {} ({} KB)",
                    out_path.display(),
                    job_bytes.len() / 1024
                );
            }

            let Some(host) = ip else {
                bail!("specifica --ip <IP-STAMPANTE> oppure usa --dry-run / --out");
            };

            println!(
                "Invio PDF Direct ({} KB) a {host}:{port}...",
                job_bytes.len() / 1024
            );
            let sent = send_raw_job(&host, port, &job_bytes).await?;
            println!("Fatto! Inviati {sent} byte alla stampante.");
        }

        Commands::TestPage {
            ppd,
            ip,
            port,
            options,
            force,
            dry_run,
            out,
        } => {
            let doc = parse_ppd_file(&ppd)?;

            let mut selected = HashMap::new();
            for pair in options {
                let Some((k, v)) = pair.split_once('=') else {
                    bail!("formato opzione non valido '{pair}': usa Chiave=Valore");
                };
                selected.insert(k.trim().to_string(), v.trim().to_string());
            }

            let built = match build_ppd_setup(&doc, &selected, force) {
                Ok(b) => b,
                Err(err) => {
                    let conflicts = keyplate_ppd::validate_selection(&doc, &selected);
                    for c in conflicts {
                        eprintln!(
                            "Conflitto: *{} {} incompatibile con *{} {}",
                            c.constraint.option1, c.selected1, c.constraint.option2, c.selected2
                        );
                    }
                    return Err(err.into());
                }
            };

            if !built.conflicts.is_empty() {
                eprintln!(
                    "Attenzione: {} conflitti ignorati tramite --force.",
                    built.conflicts.len()
                );
            }

            let printer_name = doc.model_name.as_deref().unwrap_or("Unknown Printer");
            let ps = generate_diagnostic_ps(printer_name, &built.setup_ps, &built.resolved_summary);
            let job_bytes = wrap_postscript_job("Keyplate Diagnostic", ps.as_bytes());

            if let Some(out_path) = out {
                std::fs::write(&out_path, &job_bytes)?;
                println!(
                    "Job salvato in {} ({} byte).",
                    out_path.display(),
                    job_bytes.len()
                );
            }

            if dry_run {
                println!("{}", String::from_utf8_lossy(&job_bytes));
                return Ok(());
            }

            let Some(host) = ip else {
                bail!("specifica --ip <IP-STAMPANTE> oppure usa --dry-run / --out");
            };

            println!("Invio {} byte a {host}:{port}...", job_bytes.len());
            let sent = send_raw_job(&host, port, &job_bytes).await?;
            println!("Fatto! Inviati {sent} byte alla stampante.");
        }
        Commands::ScanProbe { ip, save_xml } => {
            if let Some(target_ip) = ip {
                print!("Controllo eSCL/AirScan su {target_ip}... ");
                match escl::probe_escl(&target_ip.to_string()).await {
                    Some(url) => println!("TROVATO ({url})"),
                    None => println!("non supportato (normale sulla C224e)"),
                }
            }

            println!("Invio WS-Discovery Probe (UDP 3702)...");
            let matches = discover_wsd(ip, Duration::from_secs(3)).await?;
            println!("Trovati {} endpoint WSD:\n", matches.len());

            for m in matches {
                println!("Dispositivo IP : {}", m.source_ip);
                println!(
                    "  EndpointRef  : {}",
                    m.endpoint_ref.as_deref().unwrap_or("-")
                );
                println!("  Types        : {}", m.types);
                println!("  XAddrs       : {:?}", m.xaddrs);

                for xaddr in &m.xaddrs {
                    if !xaddr.starts_with("http://") {
                        continue;
                    }
                    match fetch_device_metadata(xaddr, m.endpoint_ref.as_deref()).await {
                        Ok(info) => {
                            println!("  HTTP {} (WSA: {})", info.http_status, info.wsa_namespace);
                            println!(
                                "  Modello      : {} — {} ({})",
                                info.manufacturer.as_deref().unwrap_or("?"),
                                info.model_name.as_deref().unwrap_or("?"),
                                info.friendly_name.as_deref().unwrap_or("-")
                            );
                            if let Some(scan_url) = info.scan_service_url {
                                println!("  ScanService  : {scan_url}");
                                let caps = get_scanner_capabilities(&scan_url, &info.wsa_namespace)
                                    .await?;
                                println!("  Caps HTTP    : {}", caps.http_status);
                                println!(
                                    "  Stato scanner: {}",
                                    caps.state.as_deref().unwrap_or("?")
                                );
                                println!(
                                    "  Sorgenti     : Vetro={} | ADF={} | ADF Fronte/Retro={}",
                                    caps.has_platen, caps.has_adf, caps.has_adf_duplex
                                );
                                println!("  Modalità col.: {:?}", caps.color_modes);
                                println!("  Formati file : {:?}", caps.formats);
                                println!("  DPI rilevati : {:?}", caps.resolutions_dpi);

                                if let Some(ref xml_path) = save_xml {
                                    std::fs::write(xml_path, &caps.raw_xml)?;
                                    println!("  XML salvato  : {}", xml_path.display());
                                }
                            } else {
                                println!("  Nessun ScanService trovato. Risposta grezza:");
                                let preview: String = info.raw_xml.chars().take(1200).collect();
                                println!("{preview}");
                                if let Some(ref xml_path) = save_xml {
                                    std::fs::write(xml_path, &info.raw_xml)?;
                                    println!("  XML metadati salvato in: {}", xml_path.display());
                                }
                            }
                        }
                        Err(e) => println!("  Errore lettura metadati da {xaddr}: {e}"),
                    }
                }
                println!();
            }
        }

        Commands::Scan {
            ip,
            source,
            dpi,
            color,
            format,
            paper,
            brightness,
            contrast,
            merge_pdf,
            out,
        } => {
            println!("Ricerca ScanService WSD su {ip}...");
            let mut target_endpoint = None;

            if let Ok(matches) = discover_wsd(Some(ip), Duration::from_secs(3)).await {
                for m in matches {
                    for xaddr in &m.xaddrs {
                        if !xaddr.starts_with("http://") {
                            continue;
                        }
                        if let Ok(info) =
                            fetch_device_metadata(xaddr, m.endpoint_ref.as_deref()).await
                            && let Some(scan_url) = info.scan_service_url
                        {
                            target_endpoint = Some((scan_url, info.wsa_namespace));
                            break;
                        }
                    }
                    if target_endpoint.is_some() {
                        break;
                    }
                }
            }

            let (scan_url, wsa_ns) = target_endpoint.unwrap_or_else(|| {
                let fallback = format!("http://{ip}:8080/ScannerService");
                println!("Discovery UDP scaduta, uso endpoint diretto: {fallback}");
                (
                    fallback,
                    "http://schemas.xmlsoap.org/ws/2004/08/addressing".to_string(),
                )
            });

            let caps = get_scanner_capabilities(&scan_url, &wsa_ns).await.ok();
            if let Some(ref c) = caps {
                println!(
                    "Stato attuale scanner: {}",
                    c.state.as_deref().unwrap_or("sconosciuto")
                );
            }

            if merge_pdf && matches!(color, CliScanColor::Bw) {
                bail!(
                    "--merge-pdf supporta --color color o --color gray (per il bianco/nero 1-bit usa --format pdf senza --merge-pdf)"
                );
            }

            let wsd_color = match color {
                CliScanColor::Color => ScanColorMode::Color,
                CliScanColor::Gray => ScanColorMode::Grayscale,
                CliScanColor::Bw => ScanColorMode::BlackAndWhite,
            };
            // Con --merge-pdf chiediamo JPEG nativi allo scanner e li assembliamo senza perdite in un unico PDF
            let wsd_format = if merge_pdf {
                ScanFormat::Jpeg
            } else {
                match format {
                    CliScanFormat::Jpg => ScanFormat::Jpeg,
                    CliScanFormat::Pdf => ScanFormat::PdfA,
                    CliScanFormat::Tiff => ScanFormat::Tiff,
                }
            };
            let wsd_paper = match paper {
                CliScanPaper::A4 => ScanPaperSize::A4,
                CliScanPaper::A3 => ScanPaperSize::A3,
                CliScanPaper::A5 => ScanPaperSize::A5,
                CliScanPaper::Letter => ScanPaperSize::Letter,
                CliScanPaper::Auto => ScanPaperSize::Auto,
            };

            let mut all_pages = Vec::new();

            if matches!(source, CliScanSource::PlatenDuplex) {
                let req = ScanRequest {
                    source: ScanSource::Platen,
                    dpi,
                    color: wsd_color,
                    format: wsd_format,
                    paper: wsd_paper,
                    brightness,
                    contrast,
                };
                validate_scan_request(&req, caps.as_ref())?;

                println!("Scansione FRONTE dal vetro ({dpi} DPI)...");
                all_pages.extend(scan_wsd(&scan_url, &wsa_ns, &req).await?);

                print!("Gira il foglio sul vetro e premi INVIO per scansionare il RETRO...");
                io::stdout().flush()?;
                let mut buf = String::new();
                io::stdin().read_line(&mut buf)?;

                println!("Scansione RETRO dal vetro ({dpi} DPI)...");
                all_pages.extend(scan_wsd(&scan_url, &wsa_ns, &req).await?);
            } else {
                let wsd_source = match source {
                    CliScanSource::Platen => ScanSource::Platen,
                    CliScanSource::Adf => ScanSource::Adf,
                    CliScanSource::AdfDuplex => ScanSource::AdfDuplex,
                    CliScanSource::PlatenDuplex => unreachable!(),
                };
                let req = ScanRequest {
                    source: wsd_source,
                    dpi,
                    color: wsd_color,
                    format: wsd_format,
                    paper: wsd_paper,
                    brightness,
                    contrast,
                };
                validate_scan_request(&req, caps.as_ref())?;

                println!("Avvio scansione ({:?}, {dpi} DPI)...", wsd_source);
                all_pages = scan_wsd(&scan_url, &wsa_ns, &req).await?;
            }

            if all_pages.is_empty() {
                println!("Nessuna pagina acquisita (controlla se ci sono fogli nell'ADF).");
                return Ok(());
            }

            let parent = out.parent().map(PathBuf::from).unwrap_or_default();
            let stem = out
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("scansione");

            if merge_pdf {
                let pdf_bytes = build_multipage_pdf_from_jpegs(&all_pages, dpi)?;
                let filename = format!("{stem}.pdf");
                let full_path = if parent.as_os_str().is_empty() {
                    PathBuf::from(filename)
                } else {
                    parent.join(filename)
                };
                std::fs::write(&full_path, &pdf_bytes)?;
                println!(
                    "Salvato PDF multipagina ({} pagine): {} ({} KB)",
                    all_pages.len(),
                    full_path.display(),
                    pdf_bytes.len() / 1024
                );
            } else {
                let total = all_pages.len();
                for (i, page) in all_pages.iter().enumerate() {
                    let filename = if total == 1 {
                        format!("{stem}.{}", page.extension)
                    } else {
                        format!("{stem}_pag{:02}.{}", i + 1, page.extension)
                    };
                    let full_path = if parent.as_os_str().is_empty() {
                        PathBuf::from(filename)
                    } else {
                        parent.join(filename)
                    };
                    std::fs::write(&full_path, &page.bytes)?;
                    println!(
                        "Salvata pagina {}/{total}: {} ({} KB)",
                        i + 1,
                        full_path.display(),
                        page.bytes.len() / 1024
                    );
                }
            }
        }
    }

    Ok(())
}
