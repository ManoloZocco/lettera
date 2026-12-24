//! Headless Lettera sync peer.
//!
//! Runs the same sync stack as the desktop app with no GUI, so replication can
//! be tested between real machines on different networks:
//!
//! ```text
//! # on machine A
//! sync-peer create --data-dir /tmp/peer-a --new-doc "Prova=ciao dal Mac"
//! # → prints a ticket
//!
//! # on machine B
//! sync-peer join --ticket <TICKET> --data-dir /tmp/peer-b
//! ```
//!
//! Both sides print every sync event and periodically dump what they hold, so
//! convergence is visible without any interface.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use sync_core::network;
use sync_core::{store, SyncEvent, SyncObserver};

#[derive(Parser)]
#[command(name = "sync-peer", about = "Headless Lettera sync peer")]
struct Cli {
    /// Directory holding this peer's documents and identity.
    #[arg(long, default_value = "./lettera-peer-data", global = true)]
    data_dir: PathBuf,

    /// Create a document at startup, as "Title=Content".
    #[arg(long, global = true)]
    new_doc: Option<String>,

    /// Append a timestamped line to our own document every N seconds.
    /// Use it to prove that changes flow continuously in both directions.
    #[arg(long, global = true)]
    edit_interval: Option<u64>,

    /// How often to print the documents we hold, in seconds.
    #[arg(long, default_value_t = 15, global = true)]
    report_interval: u64,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new space and print the ticket to share.
    Create,
    /// Join an existing space using a ticket.
    Join {
        #[arg(long)]
        ticket: String,
    },
}

/// Prints every event as it happens.
struct LoggingObserver;

impl SyncObserver for LoggingObserver {
    fn on_event(&self, event: SyncEvent) {
        match event {
            SyncEvent::PeersChanged(count) => {
                println!("[event] peers connected: {}", count);
            }
            SyncEvent::StateChanged(status) => {
                println!(
                    "[event] sync running={} peers={}",
                    status.running, status.peer_count
                );
            }
            SyncEvent::DocumentUpdated(meta) => {
                println!("[event] document updated from a peer: {} ({})", meta.title, meta.id);
            }
            SyncEvent::DocumentMoved { from, to } => {
                println!("[event] document moved by a peer: {} -> {}", from, to);
            }
            SyncEvent::DocumentDeleted(meta) => {
                println!(
                    "[event] document deleted by a peer: {} ({})",
                    meta.path.as_deref().unwrap_or("senza chiave"),
                    meta.id
                );
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), String> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let cli = Cli::parse();

    std::fs::create_dir_all(&cli.data_dir)
        .map_err(|e| format!("Cannot create data dir: {}", e))?;
    store::set_data_dir(cli.data_dir.clone())?;
    println!("data dir: {}", cli.data_dir.display());

    let observer: Arc<dyn SyncObserver> = Arc::new(LoggingObserver);

    let ticket = match &cli.command {
        Command::Create => {
            let ticket = network::sync_start(observer.clone()).await?;
            println!("\n=== SPACE CREATED ===");
            println!("Share this ticket with the other peer:\n");
            println!("{}\n", ticket);
            ticket
        }
        Command::Join { ticket } => {
            let joined = network::sync_join(observer.clone(), ticket.clone()).await?;
            println!("\n=== JOINED SPACE ===");
            println!("Updated ticket (includes this peer):\n");
            println!("{}\n", joined);
            joined
        }
    };
    let _ = ticket;

    // Our own document, used for the periodic edits.
    let mut own_doc_id = None;
    if let Some(spec) = &cli.new_doc {
        let (title, content) = spec.split_once('=').unwrap_or((spec.as_str(), ""));
        let meta = store::create_document(title, content)?;
        println!("created document {} ({})", meta.title, meta.id);
        own_doc_id = Some(meta.id);
    }

    if let Some(secs) = cli.edit_interval {
        let doc_id = match own_doc_id.clone() {
            Some(id) => id,
            None => {
                // Nothing to edit yet — make something so the flag still works.
                let meta = store::create_document("Peer log", "")?;
                println!("created document {} ({}) for periodic edits", meta.title, meta.id);
                own_doc_id = Some(meta.id.clone());
                meta.id
            }
        };

        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(secs.max(1)));
            loop {
                tick.tick().await;

                let current = match store::get_document(&doc_id) {
                    Ok(Some(data)) => data.content,
                    _ => String::new(),
                };
                let line = format!(
                    "{}{}",
                    if current.is_empty() { "" } else { "\n" },
                    chrono::Utc::now().format("%H:%M:%S UTC — riga dal peer")
                );

                if let Err(e) = store::update_content(&doc_id, &format!("{}{}", current, line)) {
                    eprintln!("failed to edit document: {}", e);
                } else {
                    println!("[local] appended a line to {}", doc_id);
                }
            }
        });
    }
    let _ = own_doc_id;

    // Periodic report of what this peer holds.
    let report_secs = cli.report_interval.max(1);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(report_secs));
        loop {
            tick.tick().await;
            report().await;
        }
    });

    println!("Peer running. Press Ctrl-C to stop.\n");
    tokio::signal::ctrl_c()
        .await
        .map_err(|e| format!("Failed to listen for Ctrl-C: {}", e))?;

    println!("\nshutting down...");
    network::sync_stop(Arc::new(LoggingObserver)).await?;
    report().await;

    Ok(())
}

/// Print peer count and a preview of every document held locally.
async fn report() {
    let status = network::sync_status().await.ok();
    let peers = status.as_ref().map(|s| s.peer_count).unwrap_or(0);

    match store::list_documents() {
        Ok(docs) => {
            println!("--- report: {} peer(s), {} document(s) ---", peers, docs.len());
            for meta in docs {
                let preview = store::get_document(&meta.id)
                    .ok()
                    .flatten()
                    .map(|d| {
                        let flat = d.content.replace('\n', " ⏎ ");
                        if flat.chars().count() > 90 {
                            format!("{}…", flat.chars().take(90).collect::<String>())
                        } else {
                            flat
                        }
                    })
                    .unwrap_or_default();

                println!("  [{}] {} — {}", &meta.id[..8], meta.title, preview);
            }
        }
        Err(e) => eprintln!("failed to list documents: {}", e),
    }
}
