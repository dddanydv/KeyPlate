mod snmp_agent;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use anyhow::Result;
use clap::Parser;
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, UdpSocket};
use tracing::info;

#[derive(Debug, Parser)]
#[command(name = "keyplate-sim", about = "Simulatore hardware stampante di rete (TCP 9100 + SNMPv2c)")]
struct Args {
    /// Indirizzo di bind (default 127.0.0.1)
    #[arg(long, default_value = "127.0.0.1")]
    bind: String,

    /// Porta TCP RAW (9100 standard o porta non privilegiata es. 19100)
    #[arg(long, default_value_t = 19100)]
    raw_port: u16,

    /// Porta UDP SNMP (161 standard o porta non privilegiata es. 1161)
    #[arg(long, default_value_t = 1161)]
    snmp_port: u16,

    /// Community SNMP v2c
    #[arg(long, default_value = "public")]
    community: String,

    /// Modello stampante dichiarato via SNMP
    #[arg(long, default_value = "KONICA MINOLTA bizhub C224e")]
    model: String,

    /// Numero di serie simulato
    #[arg(long, default_value = "SIM-KM-224E-001")]
    serial: String,

    /// Cartella opzionale dove salvare i job RAW ricevuti per ispezione
    #[arg(long)]
    save_dir: Option<PathBuf>,
}

struct SimState {
    model: String,
    serial: String,
    sys_name: String,
    community: String,
    total_pages: AtomicU64,
    print_jobs: AtomicU64,
    started_at: Instant,
    save_dir: Option<PathBuf>,
}

async fn run_raw_loop(listener: TcpListener, state: Arc<SimState>) {
    while let Ok((mut stream, peer)) = listener.accept().await {
        let st = state.clone();
        tokio::spawn(async move {
            let mut buf = Vec::new();
            if let Ok(n) = stream.read_to_end(&mut buf).await {
                let job_num = st.print_jobs.fetch_add(1, Ordering::Relaxed) + 1;
                st.total_pages.fetch_add(1, Ordering::Relaxed);
                info!("RAW job #{job_num} ricevuto da {peer} ({n} byte)");
                if let Some(ref dir) = st.save_dir {
                    let _ = std::fs::create_dir_all(dir);
                    let path = dir.join(format!("sim_job_{job_num:04}.prn"));
                    let _ = std::fs::write(&path, &buf);
                }
            }
        });
    }
}

async fn run_snmp_loop(socket: UdpSocket, state: Arc<SimState>) {
    let mut buf = vec![0u8; 4096];
    while let Ok((len, peer)) = socket.recv_from(&mut buf).await {
        let pages = state.total_pages.load(Ordering::Relaxed);
        let jobs = state.print_jobs.load(Ordering::Relaxed);
        let uptime = state.started_at.elapsed().as_secs().max(60);
        let mib = snmp_agent::build_printer_mib(
            &state.model,
            &state.serial,
            &state.sys_name,
            pages,
            jobs,
            uptime,
        );
        if let Some(resp) = snmp_agent::handle_snmp_packet(&buf[..len], &state.community, &mib) {
            let _ = socket.send_to(&resp, peer).await;
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    let args = Args::parse();
    let raw_addr: SocketAddr = format!("{}:{}", args.bind, args.raw_port).parse()?;
    let snmp_addr: SocketAddr = format!("{}:{}", args.bind, args.snmp_port).parse()?;

    let listener = TcpListener::bind(raw_addr).await?;
    let socket = UdpSocket::bind(snmp_addr).await?;

    let state = Arc::new(SimState {
        model: args.model,
        serial: args.serial,
        sys_name: "KEYPLATE-SIM".to_string(),
        community: args.community,
        total_pages: AtomicU64::new(10_000),
        print_jobs: AtomicU64::new(500),
        started_at: Instant::now(),
        save_dir: args.save_dir,
    });

    info!("Keyplate Simulator attivo — RAW TCP su {raw_addr} | SNMP UDP su {snmp_addr}");
    tokio::join!(
        run_raw_loop(listener, state.clone()),
        run_snmp_loop(socket, state)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn e2e_raw9100_and_snmp_telemetry_against_simulator() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let raw_port = listener.local_addr().unwrap().port();
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let snmp_addr = socket.local_addr().unwrap();

        let state = Arc::new(SimState {
            model: "KONICA MINOLTA bizhub C224e".to_string(),
            serial: "SIM-TEST-999".to_string(),
            sys_name: "SIM-HOST".to_string(),
            community: "public".to_string(),
            total_pages: AtomicU64::new(1000),
            print_jobs: AtomicU64::new(50),
            started_at: Instant::now(),
            save_dir: None,
        });

        let raw_task = tokio::spawn(run_raw_loop(listener, state.clone()));
        let snmp_task = tokio::spawn(run_snmp_loop(socket, state));

        let host_with_port = snmp_addr.to_string();
        let t1 = keyplate_net::fetch_printer_telemetry(&host_with_port, "public", Duration::from_secs(2))
            .await
            .expect("telemetria SNMP dal simulatore");

        assert_eq!(t1.model.as_deref(), Some("KONICA MINOLTA bizhub C224e"));
        assert_eq!(t1.serial_number.as_deref(), Some("SIM-TEST-999"));
        assert_eq!(t1.total_pages, Some(1000));
        assert_eq!(t1.input_trays.len(), 3);
        assert!(t1.supplies.iter().filter(|s| s.supply_type == "Toner").count() == 4);
        assert_eq!(t1.km_counters.as_ref().and_then(|k| k.print_total), Some(50));

        // Invia un job RAW 9100 reale e verifica che i contatori salgano
        let sent = keyplate_net::send_raw_job("127.0.0.1", raw_port, b"%!PS-Adobe-3.0\nshowpage\n")
            .await
            .expect("invio RAW 9100 al simulatore");
        assert!(sent > 0);

        tokio::time::sleep(Duration::from_millis(50)).await;
        let t2 = keyplate_net::fetch_printer_telemetry(&host_with_port, "public", Duration::from_secs(2))
            .await
            .expect("seconda lettura telemetria");
        assert_eq!(t2.total_pages, Some(1001));
        assert_eq!(t2.km_counters.as_ref().and_then(|k| k.print_total), Some(51));

        raw_task.abort();
        snmp_task.abort();
    }
}