//! P2P networking layer for CRDT document sync.
//!
//! Documents are replicated over an [iroh-gossip] topic. A space is identified
//! by a 32-byte *space key* which every member holds; it is the credential for
//! the space, carried inside the shareable ticket.
//!
//! The key is never put on the wire. The gossip topic is derived from it by
//! hashing, so observing the topic does not reveal the key, and every payload is
//! encrypted with XChaCha20-Poly1305 under that key. Peers that know the topic
//! but not the key therefore learn nothing about document contents, and cannot
//! inject changes either: a forged payload fails the AEAD check.
//!
//! Access is revoked by rotating the key (see [`sync_rotate_key`]), which moves
//! the space to a fresh topic and key. Holders of the old ticket are cut off
//! from everything published afterwards.
//!
//! Wire format of a gossip message: `[24-byte nonce][ciphertext]`, where the
//! plaintext is a JSON-encoded [`SyncMessage`]. Document payloads are full
//! Automerge snapshots, split into chunks so large documents fit within the
//! gossip frame limit. Full snapshots are larger than incremental changes but
//! make the protocol idempotent and order-independent, which is what makes
//! reconnects and late joiners work without extra bookkeeping.

use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use bytes::Bytes;
use chacha20poly1305::aead::rand_core::RngCore;
use chacha20poly1305::aead::{Aead, AeadCore, OsRng};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use futures_lite::StreamExt;
use iroh::address_lookup::MemoryLookup;
use iroh::endpoint::presets;
use iroh::protocol::Router;
use iroh::tls::CaTlsConfig;
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use iroh_gossip::api::{Event, GossipReceiver, GossipSender};
use iroh_gossip::proto::TopicId;
use iroh_gossip::Gossip;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;

use crate::document::DocumentMeta;
use crate::storage::PeerDeletion;
use crate::store;

/// Maximum gossip frame size. The iroh-gossip default is 4 KiB, far too small
/// for a document chunk. Every peer must configure the same value.
const MAX_MESSAGE_SIZE: usize = 1024 * 1024;

/// Raw bytes of snapshot carried per chunk. Base64 inflates by 4/3, so this
/// plus the JSON envelope and the AEAD overhead stays under the frame limit.
const MAX_CHUNK_PAYLOAD: usize = 192 * 1024;

/// Largest document we will replicate, across all its chunks.
const MAX_DOC_BYTES: usize = 32 * 1024 * 1024;

/// Cap on partially-received snapshots held in memory, so a peer sending
/// endless chunk headers cannot exhaust our memory.
const MAX_PENDING_BYTES: usize = 64 * 1024 * 1024;

/// How long an incomplete snapshot is kept before being discarded.
const PENDING_TTL: Duration = Duration::from_secs(120);

/// How long to wait for a home relay before issuing a ticket anyway.
const RELAY_WAIT: Duration = Duration::from_secs(10);

/// Domain separator for deriving the gossip topic from the space key.
const TOPIC_DOMAIN: &[u8] = b"lettera-sync-topic-v1";

/// Global P2P network state.
static NETWORK: Lazy<RwLock<Option<NetworkState>>> = Lazy::new(|| RwLock::new(None));

/// Partially-received document snapshots, keyed by snapshot id.
static PENDING: Lazy<Mutex<HashMap<String, PendingSnapshot>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

/// The symmetric secret shared by every member of a space.
type SpaceKey = [u8; 32];

pub struct NetworkState {
    endpoint: Endpoint,
    gossip: Gossip,
    router: Router,
    /// The shareable ticket string (space key + bootstrap peers).
    ticket: String,
    space_key: SpaceKey,
    sender: GossipSender,
    neighbors: Arc<RwLock<HashSet<EndpointId>>>,
    running: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerInfo {
    pub id: String,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncStatus {
    /// The ticket to share with other devices. Named `space_id` for the frontend.
    pub space_id: Option<String>,
    pub peer_count: usize,
    pub running: bool,
}

// ── Observation ───────────────────────────────────────────

/// Something that happened in the sync layer and the host may want to show.
#[derive(Debug, Clone)]
pub enum SyncEvent {
    /// The number of connected peers changed.
    PeersChanged(usize),
    /// Sync started, stopped, or moved to a new key.
    StateChanged(SyncStatus),
    /// A peer's changes were merged into a document.
    DocumentUpdated(DocumentMeta),
    /// A peer renamed or moved a file: it was `from`, and is `to` now. The
    /// update of the same document follows.
    DocumentMoved { from: String, to: String },
    /// A peer deleted a document. Carries the metadata it had locally, so the
    /// host knows which vault file to move to the trash.
    DocumentDeleted(DocumentMeta),
}

/// Receives [`SyncEvent`]s from the sync layer.
///
/// This is what keeps the crate free of any UI dependency: the desktop app
/// turns events into window messages, the headless peer just logs them.
pub trait SyncObserver: Send + Sync + 'static {
    fn on_event(&self, event: SyncEvent);
}

// ── Ticket ────────────────────────────────────────────────

/// A shareable space ticket: the space key plus peers to bootstrap from.
///
/// Bootstrapping needs at least one reachable peer — a bare key is not enough to
/// find anyone, since there is no global directory of topics.
///
/// Peers carry their full [`EndpointAddr`] (relay URL and direct addresses), not
/// just an id. Resolving a bare id relies on iroh's DNS discovery, which is dead
/// weight on networks that block external DNS — exactly the restrictive networks
/// where sync matters most. Shipping the addresses in the ticket removes that
/// dependency.
#[derive(Serialize, Deserialize)]
struct SpaceTicket {
    /// Base64-encoded 32-byte space key.
    key: String,
    /// Addresses to dial when joining.
    peers: Vec<EndpointAddr>,
}

impl SpaceTicket {
    fn encode(&self) -> Result<String, String> {
        let json = serde_json::to_vec(self).map_err(|e| format!("Failed to encode ticket: {}", e))?;
        Ok(BASE64.encode(json))
    }

    fn decode(raw: &str) -> Result<Self, String> {
        let bytes = BASE64
            .decode(raw.trim())
            .map_err(|_| "Invalid space ID: not valid base64".to_string())?;
        serde_json::from_slice(&bytes).map_err(|_| "Invalid space ID: malformed ticket".to_string())
    }

    fn space_key(&self) -> Result<SpaceKey, String> {
        let bytes = BASE64
            .decode(&self.key)
            .map_err(|_| "Invalid space ID: malformed key".to_string())?;

        <SpaceKey>::try_from(bytes.as_slice())
            .map_err(|_| "Invalid space ID: key has the wrong length".to_string())
    }
}

/// Generate a random 32-byte space key, straight from the OS CSPRNG.
fn random_space_key() -> SpaceKey {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

/// Derive the gossip topic from the space key.
///
/// Hashing means the topic — which is visible to the gossip network — cannot be
/// used to recover the key that decrypts the payloads.
fn derive_topic(key: &SpaceKey) -> TopicId {
    let mut hasher = Sha256::new();
    hasher.update(TOPIC_DOMAIN);
    hasher.update(key);
    TopicId::from_bytes(hasher.finalize().into())
}

// ── Payload encryption ────────────────────────────────────

/// Encrypt a plaintext payload, returning `nonce || ciphertext`.
fn encrypt_payload(key: &SpaceKey, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let cipher = XChaCha20Poly1305::new(key.into());

    // XChaCha20's 192-bit nonce is large enough that random generation is safe:
    // collisions are negligible without any counter state to keep across runs.
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);

    let ciphertext = cipher
        .encrypt(&nonce, plaintext)
        .map_err(|_| "Failed to encrypt payload".to_string())?;

    let mut out = Vec::with_capacity(nonce.len() + ciphertext.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypt a `nonce || ciphertext` payload.
///
/// Failure means the message was not produced by a holder of the space key —
/// stale ticket, corruption, or a forgery — and the caller must drop it.
fn decrypt_payload(key: &SpaceKey, raw: &[u8]) -> Result<Vec<u8>, String> {
    if raw.len() < 24 {
        return Err("Payload too short".to_string());
    }

    let (nonce_bytes, ciphertext) = raw.split_at(24);
    let cipher = XChaCha20Poly1305::new(key.into());

    cipher
        .decrypt(XNonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|_| "Failed to decrypt payload (wrong key or tampered message)".to_string())
}

// ── TLS trust for relay/discovery services ────────────────

/// Trust anchors for the plain-TLS services iroh talks to: relays, pkarr
/// servers, DNS-over-HTTPS.
///
/// We use the operating system's certificate store rather than iroh's default
/// bundled Mozilla roots. Corporate networks routinely intercept TLS, presenting
/// their own CA; that CA is installed in the OS store (which is why browsers
/// work) but is absent from the bundled set, so the default configuration fails
/// every relay handshake with `CaUsedAsEndEntity` and sync never connects.
///
/// This does not weaken document security. These roots only authenticate the
/// relay and discovery services, which merely forward opaque packets. Peer
/// authentication uses iroh's own key-based mechanism, and our payloads are
/// separately encrypted with the space key, so an intercepting middlebox still
/// sees nothing but ciphertext.
///
/// A site whose CA is not in the OS store can drop PEM certificates into
/// `<data dir>/sync/extra-ca.pem`.
fn ca_tls_config() -> CaTlsConfig {
    let config = CaTlsConfig::system();

    let Ok(path) = store::sync_dir().map(|dir| dir.join("extra-ca.pem")) else {
        return config;
    };

    let Ok(pem) = fs::read(&path) else {
        return config;
    };

    match rustls_pemfile::certs(&mut pem.as_slice()).collect::<Result<Vec<_>, _>>() {
        Ok(certs) if !certs.is_empty() => {
            log::info!("[P2P] Trusting {} extra CA cert(s) from {}", certs.len(), path.display());
            config.with_extra_roots(certs)
        }
        Ok(_) => {
            log::warn!("[P2P] {} contains no certificates", path.display());
            config
        }
        Err(e) => {
            log::warn!("[P2P] Could not parse {}: {}", path.display(), e);
            config
        }
    }
}

// ── Endpoint identity ─────────────────────────────────────

/// Path of the persisted endpoint secret key.
fn secret_key_path() -> Result<PathBuf, String> {
    Ok(store::sync_dir()?.join("endpoint.key"))
}

/// Write the endpoint key, owner-readable from the moment it exists.
///
/// Creating the file and then relaxing to `0600` leaves a window in which any
/// local user can read the key, so the mode is set at creation instead.
/// Windows has no equivalent here: the file inherits the directory's ACL.
fn write_secret_key(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;

    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    let mut file = options
        .open(path)
        .map_err(|e| format!("Failed to persist endpoint key: {}", e))?;
    file.write_all(bytes)
        .map_err(|e| format!("Failed to persist endpoint key: {}", e))?;

    Ok(())
}

/// Load the endpoint secret key, generating and persisting one on first run.
///
/// The key must be stable across restarts: it *is* our endpoint id, and tickets
/// already shared with other devices name that id as a bootstrap peer. A fresh
/// key on every launch would silently invalidate every ticket handed out so far.
fn load_or_create_secret_key() -> Result<SecretKey, String> {
    let path = secret_key_path()?;

    if let Ok(bytes) = fs::read(&path) {
        match <[u8; 32]>::try_from(bytes.as_slice()) {
            Ok(arr) => return Ok(SecretKey::from_bytes(&arr)),
            Err(_) => log::warn!(
                "[P2P] Ignoring malformed key at {}, generating a new one",
                path.display()
            ),
        }
    }

    let key = SecretKey::generate();

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create sync directory: {}", e))?;
    }
    write_secret_key(&path, &key.to_bytes())?;

    log::info!("[P2P] Generated new endpoint key at {}", path.display());
    Ok(key)
}

// ── Wire protocol ─────────────────────────────────────────

#[derive(Serialize, Deserialize)]
#[serde(tag = "type")]
enum SyncMessage {
    /// One chunk of a full Automerge snapshot, base64-encoded.
    Doc {
        doc_id: String,
        /// Hash of the complete snapshot: identifies the chunk set and lets the
        /// receiver verify what it reassembled.
        snapshot_id: String,
        index: u32,
        total: u32,
        data: String,
    },
    /// A document was deleted by a peer, that knew it up to `heads`. Who has more keeps it, and sends it back.
    Delete {
        doc_id: String,
        /// Not in the messages of the older versions, that ignore it.
        #[serde(default)]
        heads: Vec<String>,
    },
    /// Ask peers to send everything they have.
    RequestAll,
}

impl SyncMessage {
    fn encrypted(&self, key: &SpaceKey) -> Result<Bytes, String> {
        let json =
            serde_json::to_vec(self).map_err(|e| format!("Failed to encode sync message: {}", e))?;
        Ok(Bytes::from(encrypt_payload(key, &json)?))
    }
}

fn snapshot_id(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_encode(&hasher.finalize())
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

// ── Chunk reassembly ──────────────────────────────────────

struct PendingSnapshot {
    doc_id: String,
    parts: Vec<Option<Vec<u8>>>,
    bytes: usize,
    started: Instant,
}

/// Take in one chunk; return the complete snapshot once the last one lands.
///
/// Chunks may arrive out of order or more than once — gossip guarantees
/// neither — so parts are stored by index and duplicates are ignored.
fn accept_chunk(
    snapshot_id_hex: &str,
    doc_id: &str,
    index: u32,
    total: u32,
    data: Vec<u8>,
) -> Option<Vec<u8>> {
    if total == 0 || index >= total {
        log::warn!("[P2P] Discarding chunk with bad index {}/{}", index, total);
        return None;
    }

    if total as usize * MAX_CHUNK_PAYLOAD > MAX_DOC_BYTES + MAX_CHUNK_PAYLOAD {
        log::warn!("[P2P] Discarding oversized document announced as {} chunks", total);
        return None;
    }

    // Single-chunk documents are the common case; skip the buffer entirely.
    if total == 1 {
        return Some(data);
    }

    let mut pending = match PENDING.lock() {
        Ok(p) => p,
        Err(e) => {
            log::error!("[P2P] Pending chunk buffer poisoned: {}", e);
            return None;
        }
    };

    purge_stale(&mut pending);

    let entry = pending
        .entry(snapshot_id_hex.to_string())
        .or_insert_with(|| PendingSnapshot {
            doc_id: doc_id.to_string(),
            parts: vec![None; total as usize],
            bytes: 0,
            started: Instant::now(),
        });

    if entry.parts.len() != total as usize {
        log::warn!("[P2P] Inconsistent chunk count for snapshot {}", snapshot_id_hex);
        pending.remove(snapshot_id_hex);
        return None;
    }

    if entry.parts[index as usize].is_none() {
        entry.bytes += data.len();
        entry.parts[index as usize] = Some(data);
    }

    if entry.parts.iter().any(|p| p.is_none()) {
        return None;
    }

    let entry = pending.remove(snapshot_id_hex)?;
    let mut snapshot = Vec::with_capacity(entry.bytes);
    for part in entry.parts.into_iter().flatten() {
        snapshot.extend_from_slice(&part);
    }

    // Reject a reassembly that doesn't hash to what the sender announced.
    if snapshot_id(&snapshot) != snapshot_id_hex {
        log::warn!("[P2P] Reassembled snapshot for {} failed its hash check", doc_id);
        return None;
    }

    Some(snapshot)
}

/// Drop incomplete snapshots that timed out, then enforce the memory cap.
fn purge_stale(pending: &mut HashMap<String, PendingSnapshot>) {
    let now = Instant::now();
    pending.retain(|id, entry| {
        let keep = now.duration_since(entry.started) < PENDING_TTL;
        if !keep {
            log::warn!("[P2P] Discarding stale partial snapshot {} for {}", id, entry.doc_id);
        }
        keep
    });

    let mut total: usize = pending.values().map(|e| e.bytes).sum();
    while total > MAX_PENDING_BYTES {
        let Some(oldest) = pending
            .iter()
            .min_by_key(|(_, e)| e.started)
            .map(|(id, _)| id.clone())
        else {
            break;
        };

        if let Some(entry) = pending.remove(&oldest) {
            log::warn!("[P2P] Dropping partial snapshot {} to stay within the memory cap", oldest);
            total -= entry.bytes;
        }
    }
}

fn clear_pending() {
    if let Ok(mut pending) = PENDING.lock() {
        pending.clear();
    }
}

// ── Commands ──────────────────────────────────────────────

/// Start a new sync space. Returns the ticket to share with other devices.
pub async fn sync_start(observer: Arc<dyn SyncObserver>) -> Result<String, String> {
    log::info!("[P2P] sync_start called");

    let mut network = NETWORK.write().await;
    if network.is_some() {
        log::warn!("[P2P] Sync already running");
        return Err("Sync already running".to_string());
    }

    let state = spawn_network(observer.clone(), random_space_key(), Vec::new()).await?;
    let ticket = state.ticket.clone();

    *network = Some(state);
    emit_state_changed(&observer, Some(&ticket), 0, true);
    log::info!("[P2P] Space created, sync_start complete");

    Ok(ticket)
}

/// Join an existing sync space from a ticket.
pub async fn sync_join(observer: Arc<dyn SyncObserver>, space_id: String) -> Result<String, String> {
    log::info!("[P2P] sync_join called");

    let mut network = NETWORK.write().await;
    if network.is_some() {
        log::warn!("[P2P] Sync already running");
        return Err("Sync already running".to_string());
    }

    let ticket = SpaceTicket::decode(&space_id)?;
    let space_key = ticket.space_key()?;
    let mut bootstrap = ticket.peers.clone();

    if bootstrap.is_empty() {
        return Err("Invalid space ID: no peers to connect to".to_string());
    }

    // Our own address may be in the ticket — when this device created the space
    // and is now reconnecting to it after a restart. Dialing ourselves is
    // pointless, and an empty bootstrap list after filtering is legitimate.
    let me = load_or_create_secret_key()?.public();
    bootstrap.retain(|peer| peer.id != me);

    log::info!("[P2P] Joining space via {} bootstrap peer(s)", bootstrap.len());

    let mut state = spawn_network(observer.clone(), space_key, bootstrap).await?;

    // Re-issue the ticket including ourselves, so this device can also serve as
    // a bootstrap peer for the next one.
    let mut peers = ticket.peers.clone();
    let our_addr = state.endpoint.addr();
    peers.retain(|peer| peer.id != our_addr.id);
    peers.push(our_addr);

    state.ticket = SpaceTicket {
        key: ticket.key.clone(),
        peers,
    }
    .encode()?;

    let ticket_out = state.ticket.clone();
    *network = Some(state);
    emit_state_changed(&observer, Some(&ticket_out), 0, true);
    log::info!("[P2P] sync_join complete");

    Ok(ticket_out)
}

/// Stop syncing and tear down the network.
pub async fn sync_stop(observer: Arc<dyn SyncObserver>) -> Result<(), String> {
    log::info!("[P2P] sync_stop called");

    let mut network = NETWORK.write().await;
    let Some(state) = network.take() else {
        log::debug!("[P2P] sync_stop: nothing running");
        emit_state_changed(&observer, None, 0, false);
        return Ok(());
    };

    shutdown_state(state).await;

    emit_state_changed(&observer, None, 0, false);
    log::info!("[P2P] sync_stop complete");
    Ok(())
}

/// Rotate the space key, revoking every ticket handed out so far.
///
/// This is how a lost or over-shared ticket is dealt with: the space moves to a
/// brand new key and topic, so old ticket holders can neither read nor write
/// anything published from now on. They keep whatever they already replicated —
/// that cannot be recalled — and every device you still want in the space has to
/// be re-added with the new ticket.
pub async fn sync_rotate_key(observer: Arc<dyn SyncObserver>) -> Result<String, String> {
    log::info!("[P2P] sync_rotate_key called");

    let mut network = NETWORK.write().await;
    let Some(previous) = network.take() else {
        return Err("Sync is not running".to_string());
    };

    shutdown_state(previous).await;

    let state = spawn_network(observer.clone(), random_space_key(), Vec::new()).await?;
    let ticket = state.ticket.clone();

    *network = Some(state);
    emit_state_changed(&observer, Some(&ticket), 0, true);
    log::info!("[P2P] Key rotated, previous tickets are now void");

    Ok(ticket)
}

/// Get the list of currently connected peers.
pub async fn sync_peers() -> Result<Vec<PeerInfo>, String> {
    let network = NETWORK.read().await;

    let Some(state) = network.as_ref() else {
        return Ok(vec![]);
    };

    let neighbors = state.neighbors.read().await;
    Ok(neighbors
        .iter()
        .map(|id| PeerInfo {
            id: id.to_string(),
            connected: true,
        })
        .collect())
}

/// Get the current sync status.
pub async fn sync_status() -> Result<SyncStatus, String> {
    let network = NETWORK.read().await;

    match network.as_ref() {
        Some(state) => {
            let peer_count = state.neighbors.read().await.len();
            Ok(SyncStatus {
                space_id: Some(state.ticket.clone()),
                peer_count,
                running: state.running.load(Ordering::Relaxed),
            })
        }
        None => Ok(SyncStatus {
            space_id: None,
            peer_count: 0,
            running: false,
        }),
    }
}

// ── Network setup ─────────────────────────────────────────

async fn spawn_network(
    observer: Arc<dyn SyncObserver>,
    space_key: SpaceKey,
    bootstrap: Vec<EndpointAddr>,
) -> Result<NetworkState, String> {
    log::info!("[P2P] Binding endpoint with N0 preset...");
    let secret_key = load_or_create_secret_key()?;

    // Feed the ticket's addresses straight into the address book, so dialling a
    // peer never has to go through DNS discovery.
    let known_peers = MemoryLookup::new();
    for addr in &bootstrap {
        known_peers.add_endpoint_info(addr.clone());
    }

    let endpoint = Endpoint::builder(presets::N0)
        .secret_key(secret_key)
        .ca_tls_config(ca_tls_config())
        .address_lookup(known_peers)
        .bind()
        .await
        .map_err(|e| {
            log::error!("[P2P] Failed to bind endpoint: {}", e);
            format!("Failed to bind endpoint: {}", e)
        })?;

    let endpoint_id = endpoint.id();
    log::info!("[P2P] Endpoint bound, ID: {}", endpoint_id);

    // Wait for a relay before publishing our ticket: until the home relay is
    // assigned, `endpoint.addr()` has no relay URL, and a ticket without one is
    // useless to a peer that cannot reach us directly.
    tokio::select! {
        _ = endpoint.online() => log::info!("[P2P] Home relay connected"),
        _ = tokio::time::sleep(RELAY_WAIT) => {
            log::warn!("[P2P] No relay after {:?} — the ticket may only work on the local network", RELAY_WAIT);
        }
    }

    let our_addr = endpoint.addr();
    log::info!("[P2P] Our address: {:?}", our_addr.addrs);

    let gossip = Gossip::builder()
        .max_message_size(MAX_MESSAGE_SIZE)
        .spawn(endpoint.clone());
    log::info!("[P2P] Gossip protocol spawned");

    let router = Router::builder(endpoint.clone())
        .accept(iroh_gossip::ALPN, gossip.clone())
        .spawn();
    log::info!("[P2P] Router configured");

    let topic = derive_topic(&space_key);

    let bootstrap_ids: Vec<EndpointId> = bootstrap.iter().map(|addr| addr.id).collect();

    // Subscribe without waiting: `subscribe_and_join` would block until a peer
    // shows up, which never happens for the device that creates the space.
    let topic_handle = gossip.subscribe(topic, bootstrap_ids).await.map_err(|e| {
        log::error!("[P2P] Failed to subscribe to topic: {}", e);
        format!("Failed to subscribe to topic: {}", e)
    })?;
    log::info!("[P2P] Subscribed to topic {}", topic.fmt_short());

    let (sender, receiver) = topic_handle.split();
    let neighbors = Arc::new(RwLock::new(HashSet::new()));
    let running = Arc::new(AtomicBool::new(true));

    let ticket = SpaceTicket {
        key: BASE64.encode(space_key),
        peers: vec![our_addr],
    }
    .encode()?;

    tokio::spawn(event_loop(
        observer,
        receiver,
        sender.clone(),
        space_key,
        neighbors.clone(),
        running.clone(),
    ));

    Ok(NetworkState {
        endpoint,
        gossip,
        router,
        ticket,
        space_key,
        sender,
        neighbors,
        running,
    })
}

/// Tear down one network instance.
async fn shutdown_state(state: NetworkState) {
    // Signals the event loop to exit; dropping the sender also leaves the topic.
    state.running.store(false, Ordering::Relaxed);
    drop(state.sender);

    if let Err(e) = state.gossip.shutdown().await {
        log::warn!("[P2P] Gossip shutdown error: {}", e);
    }
    if let Err(e) = state.router.shutdown().await {
        log::warn!("[P2P] Router shutdown error: {}", e);
    }
    state.endpoint.close().await;

    clear_pending();
}

/// Consume gossip events until the topic closes.
async fn event_loop(
    observer: Arc<dyn SyncObserver>,
    mut receiver: GossipReceiver,
    sender: GossipSender,
    space_key: SpaceKey,
    neighbors: Arc<RwLock<HashSet<EndpointId>>>,
    running: Arc<AtomicBool>,
) {
    log::info!("[P2P] Event loop started");

    while let Some(event) = receiver.next().await {
        if !running.load(Ordering::Relaxed) {
            break;
        }

        match event {
            Ok(Event::NeighborUp(peer)) => {
                log::info!("[P2P] Neighbor up: {}", peer);
                neighbors.write().await.insert(peer);
                emit_peers_changed(&observer, neighbors.read().await.len());

                // A new neighbor may hold documents we don't have, and vice
                // versa. Push ours and ask for theirs.
                send_all_documents(&sender, &space_key).await;
                match SyncMessage::RequestAll.encrypted(&space_key) {
                    Ok(bytes) => {
                        if let Err(e) = sender.broadcast(bytes).await {
                            log::warn!("[P2P] Failed to request documents: {}", e);
                        }
                    }
                    Err(e) => log::warn!("[P2P] Failed to encode request: {}", e),
                }
            }
            Ok(Event::NeighborDown(peer)) => {
                log::info!("[P2P] Neighbor down: {}", peer);
                neighbors.write().await.remove(&peer);
                emit_peers_changed(&observer, neighbors.read().await.len());
            }
            Ok(Event::Received(msg)) => {
                handle_message(&observer, &sender, &space_key, &msg.content).await;
            }
            Ok(Event::Lagged) => {
                log::warn!("[P2P] Event stream lagged, some messages were dropped");
            }
            Err(e) => {
                log::error!("[P2P] Event stream error: {}", e);
                break;
            }
        }
    }

    running.store(false, Ordering::Relaxed);
    log::info!("[P2P] Event loop stopped");
}

async fn handle_message(
    observer: &Arc<dyn SyncObserver>,
    sender: &GossipSender,
    space_key: &SpaceKey,
    content: &Bytes,
) {
    // A message we cannot decrypt was not written by a holder of the space key.
    // Most often that is a peer still on a rotated-out ticket.
    let plaintext = match decrypt_payload(space_key, content) {
        Ok(p) => p,
        Err(e) => {
            log::warn!("[P2P] Dropping undecryptable message: {}", e);
            return;
        }
    };

    let msg: SyncMessage = match serde_json::from_slice(&plaintext) {
        Ok(m) => m,
        Err(e) => {
            log::warn!("[P2P] Ignoring malformed sync message: {}", e);
            return;
        }
    };

    match msg {
        SyncMessage::Doc {
            doc_id,
            snapshot_id: id,
            index,
            total,
            data,
        } => {
            let chunk = match BASE64.decode(&data) {
                Ok(b) => b,
                Err(e) => {
                    log::warn!("[P2P] Ignoring document {} with bad payload: {}", doc_id, e);
                    return;
                }
            };

            log::debug!(
                "[P2P] Received chunk {}/{} of document {} ({} bytes)",
                index + 1,
                total,
                doc_id,
                chunk.len()
            );

            let Some(snapshot) = accept_chunk(&id, &doc_id, index, total, chunk) else {
                return;
            };

            match store::merge_remote_document(&snapshot) {
                Ok(Some((meta, moved_from))) => {
                    log::info!("[P2P] Merged remote document {}", meta.id);
                    if let (Some(from), Some(to)) = (moved_from, meta.path.clone()) {
                        observer.on_event(SyncEvent::DocumentMoved { from, to });
                    }
                    observer.on_event(SyncEvent::DocumentUpdated(meta));
                }
                Ok(None) => match store::still_deleted(&doc_id, &snapshot) {
                    // The peer was off when it was deleted here.
                    Ok(Some(heads)) => send_delete(sender, space_key, doc_id, heads).await,
                    Ok(None) => log::debug!("[P2P] Document {} already up to date", doc_id),
                    Err(e) => log::warn!("[P2P] Could not tell if document {} was deleted: {}", doc_id, e),
                },
                Err(e) => log::warn!("[P2P] Failed to merge document {}: {}", doc_id, e),
            }
        }
        SyncMessage::Delete { doc_id, heads } => {
            log::info!("[P2P] Peer deleted document {}", doc_id);
            match store::delete_for_peer(&doc_id, &heads) {
                Ok(PeerDeletion::Done(Some(meta))) => {
                    observer.on_event(SyncEvent::DocumentDeleted(meta));
                }
                Ok(PeerDeletion::Done(None)) => {}
                Ok(PeerDeletion::Unseen(snapshot)) => {
                    log::info!("[P2P] Document {} was changed here, and stays", doc_id);
                    broadcast_snapshot(sender, space_key, &doc_id, snapshot).await;
                }
                Ok(PeerDeletion::FileHasMore) => log::info!("[P2P] The file of document {} was changed, and stays", doc_id),
                Err(e) => log::warn!("[P2P] Failed to delete document {}: {}", doc_id, e),
            }
        }
        SyncMessage::RequestAll => {
            log::debug!("[P2P] Peer requested all documents");
            send_all_documents(sender, space_key).await;
        }
    }
}

/// Broadcast every local document as a full snapshot.
async fn send_all_documents(sender: &GossipSender, space_key: &SpaceKey) {
    let snapshots = match store::export_all_documents() {
        Ok(s) => s,
        Err(e) => {
            log::warn!("[P2P] Failed to export documents: {}", e);
            return;
        }
    };

    log::info!("[P2P] Broadcasting {} document(s)", snapshots.len());

    for (doc_id, bytes) in snapshots {
        broadcast_snapshot(sender, space_key, &doc_id, bytes).await;
    }
}

/// Send one snapshot, split across as many chunks as it needs.
async fn broadcast_snapshot(
    sender: &GossipSender,
    space_key: &SpaceKey,
    doc_id: &str,
    bytes: Vec<u8>,
) {
    if bytes.len() > MAX_DOC_BYTES {
        log::warn!(
            "[P2P] Skipping document {}: {} bytes exceeds the {} byte limit",
            doc_id,
            bytes.len(),
            MAX_DOC_BYTES
        );
        return;
    }

    let id = snapshot_id(&bytes);
    let chunks: Vec<&[u8]> = if bytes.is_empty() {
        vec![&[]]
    } else {
        bytes.chunks(MAX_CHUNK_PAYLOAD).collect()
    };
    let total = chunks.len() as u32;

    log::debug!("[P2P] Broadcasting document {} in {} chunk(s)", doc_id, total);

    for (index, chunk) in chunks.into_iter().enumerate() {
        let msg = SyncMessage::Doc {
            doc_id: doc_id.to_string(),
            snapshot_id: id.clone(),
            index: index as u32,
            total,
            data: BASE64.encode(chunk),
        };

        match msg.encrypted(space_key) {
            Ok(payload) => {
                if let Err(e) = sender.broadcast(payload).await {
                    log::warn!("[P2P] Failed to broadcast document {}: {}", doc_id, e);
                    return;
                }
            }
            Err(e) => {
                log::warn!("[P2P] Failed to encode document {}: {}", doc_id, e);
                return;
            }
        }
    }
}

fn emit_peers_changed(observer: &Arc<dyn SyncObserver>, count: usize) {
    observer.on_event(SyncEvent::PeersChanged(count));
}

/// Report that sync started, stopped, or rotated its key.
fn emit_state_changed(
    observer: &Arc<dyn SyncObserver>,
    ticket: Option<&str>,
    peer_count: usize,
    running: bool,
) {
    observer.on_event(SyncEvent::StateChanged(SyncStatus {
        space_id: ticket.map(|t| t.to_string()),
        peer_count,
        running,
    }));
}

// ── Hooks called from the sync (CRDT) module ──────────────

/// Broadcast a locally-changed document, if sync is running.
///
/// Only local edits go through here. Documents merged from the network are
/// deliberately *not* rebroadcast, which is what keeps changes from echoing
/// around the swarm forever.
pub fn broadcast_document(doc_id: String, bytes: Vec<u8>) {
    tokio::spawn(async move {
        let network = NETWORK.read().await;
        let Some(state) = network.as_ref() else {
            return;
        };
        let sender = state.sender.clone();
        let space_key = state.space_key;
        drop(network);

        broadcast_snapshot(&sender, &space_key, &doc_id, bytes).await;
    });
}

/// Broadcast a local document deletion, if sync is running.
pub fn broadcast_delete(doc_id: String, heads: Vec<String>) {
    tokio::spawn(async move {
        let network = NETWORK.read().await;
        let Some(state) = network.as_ref() else {
            return;
        };
        let sender = state.sender.clone();
        let space_key = state.space_key;
        drop(network);

        send_delete(&sender, &space_key, doc_id, heads).await;
    });
}

async fn send_delete(sender: &GossipSender, space_key: &SpaceKey, doc_id: String, heads: Vec<String>) {
    match (SyncMessage::Delete { doc_id: doc_id.clone(), heads }).encrypted(space_key) {
        Ok(payload) => {
            if let Err(e) = sender.broadcast(payload).await {
                log::warn!("[P2P] Failed to broadcast deletion of {}: {}", doc_id, e);
            }
        }
        Err(e) => log::warn!("[P2P] Failed to encode deletion of {}: {}", doc_id, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key() -> SpaceKey {
        [7u8; 32]
    }

    /// A peer address with a relay URL, as a real ticket carries.
    fn test_peer() -> EndpointAddr {
        // Must be a real key: endpoint ids are curve points, not arbitrary bytes.
        let id = SecretKey::generate().public();
        let mut addr = EndpointAddr::new(id);
        addr.addrs.insert(iroh::TransportAddr::Relay(
            "https://euw1-1.relay.n0.iroh.link./".parse().unwrap(),
        ));
        addr
    }

    #[test]
    fn ticket_roundtrip_preserves_addresses() {
        let key = random_space_key();
        let peer = test_peer();
        let ticket = SpaceTicket {
            key: BASE64.encode(key),
            peers: vec![peer.clone()],
        };

        let encoded = ticket.encode().unwrap();
        let decoded = SpaceTicket::decode(&encoded).unwrap();

        assert_eq!(decoded.space_key().unwrap(), key);
        let decoded_ids: Vec<EndpointId> = decoded.peers.iter().map(|p| p.id).collect();
        assert_eq!(decoded_ids, vec![peer.id]);
        // The relay URL must survive: without it a peer behind NAT is unreachable.
        assert_eq!(decoded.peers[0].addrs, peer.addrs);
    }

    #[test]
    fn ticket_rejects_garbage() {
        assert!(SpaceTicket::decode("not a ticket!!").is_err());
        assert!(SpaceTicket::decode(&BASE64.encode(b"{}")).is_err());

        let short_key = SpaceTicket {
            key: BASE64.encode(b"too short"),
            peers: vec![test_peer()],
        };
        let decoded = SpaceTicket::decode(&short_key.encode().unwrap()).unwrap();
        assert!(decoded.space_key().is_err());
    }

    #[test]
    fn random_keys_differ() {
        assert_ne!(random_space_key(), random_space_key());
    }

    #[test]
    fn topic_is_derived_deterministically_and_hides_the_key() {
        let key = random_space_key();
        assert_eq!(derive_topic(&key), derive_topic(&key));
        assert_ne!(derive_topic(&key), derive_topic(&random_space_key()));
        // The topic must not simply expose the key.
        assert_ne!(derive_topic(&key).as_bytes(), &key);
    }

    #[test]
    fn encryption_roundtrip() {
        let key = test_key();
        let plaintext = b"documento riservato";

        let sealed = encrypt_payload(&key, plaintext).unwrap();
        assert_ne!(&sealed[24..], plaintext.as_slice());
        assert_eq!(decrypt_payload(&key, &sealed).unwrap(), plaintext);
    }

    #[test]
    fn encryption_uses_a_fresh_nonce_each_time() {
        let key = test_key();
        let a = encrypt_payload(&key, b"same").unwrap();
        let b = encrypt_payload(&key, b"same").unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn decryption_rejects_a_rotated_out_key() {
        let sealed = encrypt_payload(&test_key(), b"secret").unwrap();
        assert!(decrypt_payload(&random_space_key(), &sealed).is_err());
    }

    #[test]
    fn decryption_rejects_tampering() {
        let key = test_key();
        let mut sealed = encrypt_payload(&key, b"secret").unwrap();
        let last = sealed.len() - 1;
        sealed[last] ^= 0xff;
        assert!(decrypt_payload(&key, &sealed).is_err());

        assert!(decrypt_payload(&key, b"tiny").is_err());
    }

    #[test]
    fn sync_message_roundtrip_through_encryption() {
        let key = test_key();
        let msg = SyncMessage::Doc {
            doc_id: "abc".to_string(),
            snapshot_id: "deadbeef".to_string(),
            index: 0,
            total: 1,
            data: BASE64.encode(b"hello"),
        };

        let sealed = msg.encrypted(&key).unwrap();
        let plaintext = decrypt_payload(&key, &sealed).unwrap();

        match serde_json::from_slice::<SyncMessage>(&plaintext).unwrap() {
            SyncMessage::Doc { doc_id, data, .. } => {
                assert_eq!(doc_id, "abc");
                assert_eq!(BASE64.decode(data).unwrap(), b"hello");
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn a_deletion_is_understood_by_the_versions_that_do_not_say_the_heads() {
        let old = serde_json::from_str(r#"{"type":"Delete","doc_id":"abc"}"#).unwrap();
        assert!(matches!(old, SyncMessage::Delete { heads, .. } if heads.is_empty()));
        let new = serde_json::to_value(SyncMessage::Delete { doc_id: "abc".into(), heads: vec!["h".into()] }).unwrap();
        assert_eq!(new, serde_json::json!({ "type": "Delete", "doc_id": "abc", "heads": ["h"] }));
    }

    #[test]
    fn chunks_reassemble_in_any_order() {
        clear_pending();

        let snapshot: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        let id = snapshot_id(&snapshot);
        let parts: Vec<Vec<u8>> = snapshot.chunks(1000).map(|c| c.to_vec()).collect();
        let total = parts.len() as u32;
        assert!(total > 2);

        // Deliver the last chunk first, and the rest backwards.
        let mut result = None;
        for index in (0..total).rev() {
            result = accept_chunk(&id, "doc", index, total, parts[index as usize].clone());
        }

        assert_eq!(result.unwrap(), snapshot);
    }

    #[test]
    fn duplicate_chunks_are_ignored() {
        clear_pending();

        let snapshot: Vec<u8> = vec![9u8; 3000];
        let id = snapshot_id(&snapshot);
        let parts: Vec<Vec<u8>> = snapshot.chunks(1000).map(|c| c.to_vec()).collect();
        let total = parts.len() as u32;

        assert!(accept_chunk(&id, "doc", 0, total, parts[0].clone()).is_none());
        assert!(accept_chunk(&id, "doc", 0, total, parts[0].clone()).is_none());
        assert!(accept_chunk(&id, "doc", 1, total, parts[1].clone()).is_none());

        let done = accept_chunk(&id, "doc", 2, total, parts[2].clone());
        assert_eq!(done.unwrap(), snapshot);
    }

    #[test]
    fn corrupted_reassembly_is_rejected() {
        clear_pending();

        let snapshot: Vec<u8> = vec![1u8; 2000];
        let id = snapshot_id(&snapshot);

        assert!(accept_chunk(&id, "doc", 0, 2, vec![1u8; 1000]).is_none());
        // Second chunk doesn't match what the id promised.
        assert!(accept_chunk(&id, "doc", 1, 2, vec![2u8; 1000]).is_none());
    }

    #[test]
    fn chunks_with_bad_indices_are_rejected() {
        clear_pending();

        assert!(accept_chunk("id", "doc", 0, 0, vec![1]).is_none());
        assert!(accept_chunk("id", "doc", 5, 3, vec![1]).is_none());
        // A chunk count that would exceed the document size cap.
        let absurd = (MAX_DOC_BYTES / MAX_CHUNK_PAYLOAD + 100) as u32;
        assert!(accept_chunk("id", "doc", 0, absurd, vec![1]).is_none());
    }

    #[test]
    fn stale_partial_snapshots_are_purged() {
        let mut pending = HashMap::new();
        pending.insert(
            "old".to_string(),
            PendingSnapshot {
                doc_id: "doc".to_string(),
                parts: vec![None, None],
                bytes: 10,
                started: Instant::now() - PENDING_TTL - Duration::from_secs(1),
            },
        );
        pending.insert(
            "fresh".to_string(),
            PendingSnapshot {
                doc_id: "doc".to_string(),
                parts: vec![None, None],
                bytes: 10,
                started: Instant::now(),
            },
        );

        purge_stale(&mut pending);

        assert!(!pending.contains_key("old"));
        assert!(pending.contains_key("fresh"));
    }
}
