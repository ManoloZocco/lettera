//! Tauri-free core of Lettera's document sync.
//!
//! This crate holds everything the sync feature needs — CRDT documents, on-disk
//! storage, and the encrypted P2P network layer — with no dependency on Tauri
//! or any GUI toolkit. The desktop app wires it to its window events; the
//! `sync-peer` binary drives it headlessly on a server, which is what makes
//! cross-network testing possible without installing a desktop stack.
//!
//! Callers observe what happens through [`SyncObserver`] instead of emitting
//! window events directly.

// Nei test unwrap() è il modo normale di far fallire il test.
#![cfg_attr(test, allow(clippy::unwrap_used))]

mod changes;
pub mod document;
pub mod network;
pub mod storage;
pub mod store;

pub use document::{CrdtDocument, DocumentMeta};
pub use network::{PeerInfo, SyncEvent, SyncObserver, SyncStatus};
pub use storage::{DocumentData, DocumentStore, Mirrored};
pub use store::{data_dir, set_data_dir, sync_dir};

/// An observer that drops every event. Useful for tests and one-shot commands.
pub struct NullObserver;

impl SyncObserver for NullObserver {
    fn on_event(&self, _event: SyncEvent) {}
}
