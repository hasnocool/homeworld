// streaming.rs — bounded async remote tile loading, cancellation and transfer accounting.
use crate::cache::{DiskTileCache, MemoryTileCache};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::runtime::Builder;
use tokio::sync::{mpsc, watch};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileId {
    pub dataset: String,
    pub release: String,
    pub level: u8,
    pub morton: u64,
}

impl TileId {
    pub fn cache_key(&self) -> String {
        format!("{}:{}:{}:{}", self.dataset, self.release, self.level, self.morton)
    }

    fn validate(&self) -> Result<(), String> {
        let safe = |value: &str| !value.is_empty() && value.len() <= 64
            && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.');
        if !safe(&self.dataset) || !safe(&self.release) {
            return Err("dataset and release identifiers must be short URL-safe tokens".into());
        }
        if self.level > 21 || self.morton >= (1_u64 << (u32::from(self.level) * 3)) {
            return Err("tile key is outside the supported Morton level".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileStar {
    pub id: String,
    pub x_ly: f64,
    pub y_ly: f64,
    pub z_ly: f64,
    #[serde(default)]
    pub magnitude: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TilePayload {
    pub schema_version: u16,
    pub tile_id: TileId,
    pub source: String,
    pub reference_frame: String,
    pub epoch: String,
    pub units: String,
    pub licence: String,
    #[serde(default)]
    pub content_hash: Option<String>,
    pub stars: Vec<TileStar>,
}

#[derive(Debug, Clone)]
pub struct LoaderConfig {
    pub base_url: String,
    pub worker_count: usize,
    pub queue_capacity: usize,
    pub result_capacity: usize,
    pub maximum_tile_bytes: usize,
    pub maximum_decoded_tile_bytes: usize,
    pub maximum_records_per_tile: usize,
    pub maximum_session_download_bytes: u64,
    pub memory_cache_bytes: usize,
    pub disk_cache_bytes: u64,
    pub request_timeout: Duration,
}

impl LoaderConfig {
    pub fn conservative(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            worker_count: 2,
            queue_capacity: 8,
            result_capacity: 10,
            maximum_tile_bytes: 4 * 1024 * 1024,
            maximum_decoded_tile_bytes: 16 * 1024 * 1024,
            maximum_records_per_tile: 100_000,
            maximum_session_download_bytes: 64 * 1024 * 1024,
            memory_cache_bytes: 512 * 1024 * 1024,
            disk_cache_bytes: 2 * 1024 * 1024 * 1024,
            request_timeout: Duration::from_secs(12),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let local_http = self.base_url.starts_with("http://127.0.0.1")
            || self.base_url.starts_with("http://localhost");
        if !self.base_url.starts_with("https://") && !local_http {
            return Err("tile service must use HTTPS (HTTP is allowed only for localhost tests)".into());
        }
        if self.worker_count == 0 || self.worker_count > 8 {
            return Err("worker_count must be between 1 and 8".into());
        }
        if self.queue_capacity == 0 || self.queue_capacity > 64 {
            return Err("queue_capacity must be between 1 and 64".into());
        }
        if self.result_capacity == 0 || self.result_capacity > 128 {
            return Err("result_capacity must be between 1 and 128".into());
        }
        if self.maximum_tile_bytes == 0 || self.maximum_tile_bytes > 16 * 1024 * 1024 {
            return Err("maximum_tile_bytes must be between 1 byte and 16 MiB".into());
        }
        if self.maximum_decoded_tile_bytes == 0 || self.maximum_decoded_tile_bytes > 64 * 1024 * 1024 {
            return Err("maximum_decoded_tile_bytes must be between 1 byte and 64 MiB".into());
        }
        if self.maximum_records_per_tile == 0 || self.maximum_records_per_tile > 1_000_000 {
            return Err("maximum_records_per_tile must be between 1 and 1,000,000".into());
        }
        if self.maximum_session_download_bytes < self.maximum_tile_bytes as u64 {
            return Err("session download budget must be at least one maximum tile".into());
        }
        if self.request_timeout.is_zero() {
            return Err("request_timeout must be non-zero".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestError {
    Duplicate,
    QueueFull,
    Closed,
    InvalidTile,
}

#[derive(Debug)]
pub struct TileResult {
    pub id: TileId,
    pub generation: u64,
    pub result: Result<Arc<TilePayload>, String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LoaderTelemetrySnapshot {
    pub queued_requests: usize,
    pub network_bytes_received: u64,
    pub cache_hits: u64,
    pub completed_requests: u64,
    pub failed_requests: u64,
    pub cancelled_requests: u64,
}

#[derive(Debug, Default)]
struct LoaderTelemetry {
    queued_requests: AtomicUsize,
    network_bytes_received: AtomicU64,
    reserved_session_bytes: AtomicU64,
    cache_hits: AtomicU64,
    completed_requests: AtomicU64,
    failed_requests: AtomicU64,
    cancelled_requests: AtomicU64,
}

impl LoaderTelemetry {
    fn snapshot(&self) -> LoaderTelemetrySnapshot {
        LoaderTelemetrySnapshot {
            queued_requests: self.queued_requests.load(Ordering::Relaxed),
            network_bytes_received: self.network_bytes_received.load(Ordering::Relaxed),
            cache_hits: self.cache_hits.load(Ordering::Relaxed),
            completed_requests: self.completed_requests.load(Ordering::Relaxed),
            failed_requests: self.failed_requests.load(Ordering::Relaxed),
            cancelled_requests: self.cancelled_requests.load(Ordering::Relaxed),
        }
    }
}

struct TileRequest {
    id: TileId,
    generation: u64,
}

pub struct TileLoader {
    request_tx: mpsc::Sender<TileRequest>,
    result_rx: Mutex<mpsc::Receiver<TileResult>>,
    generation_tx: watch::Sender<u64>,
    generation: AtomicU64,
    inflight: Arc<Mutex<HashSet<TileId>>>,
    telemetry: Arc<LoaderTelemetry>,
}

impl TileLoader {
    pub fn spawn(config: LoaderConfig, cache_root: PathBuf) -> io::Result<Self> {
        config.validate().map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
        let client = reqwest::Client::builder()
            .timeout(config.request_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(io::Error::other)?;

        let (request_tx, request_rx) = mpsc::channel(config.queue_capacity);
        let (result_tx, result_rx) = mpsc::channel(config.result_capacity);
        let (generation_tx, generation_rx) = watch::channel(0_u64);
        let inflight = Arc::new(Mutex::new(HashSet::new()));
        let telemetry = Arc::new(LoaderTelemetry::default());
        let memory_cache = Arc::new(Mutex::new(MemoryTileCache::new(config.memory_cache_bytes)));
        let disk_cache = DiskTileCache::new(cache_root, config.disk_cache_bytes, config.maximum_tile_bytes);
        let runtime = Builder::new_multi_thread()
            .worker_threads(config.worker_count)
            .enable_all()
            .build()?;

        let worker_config = Arc::new(config);
        let worker_inflight = Arc::clone(&inflight);
        let worker_telemetry = Arc::clone(&telemetry);
        drop(std::thread::Builder::new()
            .name("galactic-tile-runtime".into())
            .spawn(move || {
                runtime.block_on(run_workers(
                    worker_config,
                    request_rx,
                    result_tx,
                    WorkerContext {
                        client,
                        generation_rx,
                        inflight: worker_inflight,
                        telemetry: worker_telemetry,
                        memory_cache,
                        disk_cache,
                    },
                ));
            })?);

        Ok(Self {
            request_tx,
            result_rx: Mutex::new(result_rx),
            generation_tx,
            generation: AtomicU64::new(0),
            inflight,
            telemetry,
        })
    }

    /// Non-blocking enqueue. Duplicate in-flight tiles are coalesced and a full
    /// queue is rejected immediately instead of blocking the Bevy update thread.
    pub fn try_request(&self, id: TileId) -> Result<u64, RequestError> {
        if id.validate().is_err() { return Err(RequestError::InvalidTile); }
        let generation = self.generation.load(Ordering::Acquire);
        {
            let mut active = self.inflight.lock().map_err(|_| RequestError::Closed)?;
            if !active.insert(id.clone()) { return Err(RequestError::Duplicate); }
        }
        self.telemetry.queued_requests.fetch_add(1, Ordering::Relaxed);
        match self.request_tx.try_send(TileRequest { id: id.clone(), generation }) {
            Ok(()) => Ok(generation),
            Err(mpsc::error::TrySendError::Full(_)) => {
                self.telemetry.queued_requests.fetch_sub(1, Ordering::Relaxed);
                if let Ok(mut active) = self.inflight.lock() { active.remove(&id); }
                Err(RequestError::QueueFull)
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                self.telemetry.queued_requests.fetch_sub(1, Ordering::Relaxed);
                if let Ok(mut active) = self.inflight.lock() { active.remove(&id); }
                Err(RequestError::Closed)
            }
        }
    }

    /// Supersedes the current view generation. In-flight requests from older
    /// generations are cancelled, and queued stale requests are discarded.
    pub fn advance_generation(&self) -> u64 {
        let next = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.generation_tx.send_replace(next);
        next
    }

    pub fn try_recv(&self) -> Result<TileResult, mpsc::error::TryRecvError> {
        self.result_rx.lock().expect("tile result mutex poisoned").try_recv()
    }

    pub fn telemetry(&self) -> LoaderTelemetrySnapshot {
        self.telemetry.snapshot()
    }

    pub fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
}

struct WorkerContext {
    client: reqwest::Client,
    generation_rx: watch::Receiver<u64>,
    inflight: Arc<Mutex<HashSet<TileId>>>,
    telemetry: Arc<LoaderTelemetry>,
    memory_cache: Arc<Mutex<MemoryTileCache<TileId>>>,
    disk_cache: DiskTileCache,
}

async fn run_workers(
    config: Arc<LoaderConfig>,
    request_rx: mpsc::Receiver<TileRequest>,
    result_tx: mpsc::Sender<TileResult>,
    context: WorkerContext,
) {
    let WorkerContext { client, generation_rx, inflight, telemetry, memory_cache, disk_cache } = context;
    let shared_rx = Arc::new(tokio::sync::Mutex::new(request_rx));
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..config.worker_count {
        let rx = Arc::clone(&shared_rx);
        let tx = result_tx.clone();
        let cfg = Arc::clone(&config);
        let http = client.clone();
        let gen = generation_rx.clone();
        let active = Arc::clone(&inflight);
        let stats = Arc::clone(&telemetry);
        let memory = Arc::clone(&memory_cache);
        let disk = disk_cache.clone();
        tasks.spawn(async move {
            loop {
                let request = {
                    let mut receiver = rx.lock().await;
                    receiver.recv().await
                };
                let Some(request) = request else { break; };
                stats.queued_requests.fetch_sub(1, Ordering::Relaxed);

                let mut cancel_watch = gen.clone();
                let current_generation = *cancel_watch.borrow();
                let result = if request.generation != current_generation {
                    stats.cancelled_requests.fetch_add(1, Ordering::Relaxed);
                    Err("request superseded before execution".to_string())
                } else {
                    tokio::select! {
                        changed = cancel_watch.changed() => {
                            let _ = changed;
                            stats.cancelled_requests.fetch_add(1, Ordering::Relaxed);
                            Err("request cancelled because the view changed".to_string())
                        }
                        loaded = load_tile(&cfg, &http, &request.id, &memory, &disk, &stats) => loaded,
                    }
                };

                if result.is_ok() {
                    stats.completed_requests.fetch_add(1, Ordering::Relaxed);
                } else if !result.as_ref().err().is_some_and(|message| message.contains("cancelled") || message.contains("superseded")) {
                    stats.failed_requests.fetch_add(1, Ordering::Relaxed);
                }
                let message = TileResult { id: request.id.clone(), generation: request.generation, result };
                let _ = tx.send(message).await;
                if let Ok(mut active_set) = active.lock() { active_set.remove(&request.id); }
            }
        });
    }
    drop(result_tx);
    while tasks.join_next().await.is_some() {}
}

async fn load_tile(
    config: &LoaderConfig,
    client: &reqwest::Client,
    id: &TileId,
    memory_cache: &Arc<Mutex<MemoryTileCache<TileId>>>,
    disk_cache: &DiskTileCache,
    telemetry: &LoaderTelemetry,
) -> Result<Arc<TilePayload>, String> {
    let memory_hit = memory_cache.lock().map_err(|_| "memory cache lock poisoned")?.get(id);
    if let Some(bytes) = memory_hit {
        telemetry.cache_hits.fetch_add(1, Ordering::Relaxed);
        return parse_payload_off_thread(bytes, id.clone(), config.maximum_decoded_tile_bytes, config.maximum_records_per_tile).await;
    }

    let disk = disk_cache.clone();
    let disk_key = id.cache_key();
    let disk_data = tokio::task::spawn_blocking(move || disk.read(&disk_key))
        .await.map_err(|error| format!("disk cache task failed: {error}"))?
        .map_err(|error| format!("disk cache read failed: {error}"))?;
    if let Some(bytes) = disk_data {
        telemetry.cache_hits.fetch_add(1, Ordering::Relaxed);
        let shared: Arc<[u8]> = Arc::from(bytes);
        let parsed = parse_payload_off_thread(Arc::clone(&shared), id.clone(), config.maximum_decoded_tile_bytes, config.maximum_records_per_tile).await?;
        if let Ok(mut cache) = memory_cache.lock() { cache.insert(id.clone(), shared); }
        return Ok(parsed);
    }

    let base = config.base_url.trim_end_matches('/');
    let url = format!("{base}/tiles/{}/{}/{}/{}.json", id.dataset, id.release, id.level, id.morton);
    let response = client.get(url)
        .header(reqwest::header::ACCEPT, "application/vnd.galactic.tile+zstd, application/json")
        .send().await.map_err(|error| format!("tile request failed: {error}"))?
        .error_for_status().map_err(|error| format!("tile server returned an error: {error}"))?;
    if response.content_length().is_some_and(|length| length > config.maximum_tile_bytes as u64) {
        return Err("tile Content-Length exceeds per-tile byte budget".into());
    }
    let expected_hash = response.headers().get("x-content-sha256")
        .and_then(|value| value.to_str().ok()).map(str::to_ascii_lowercase);

    let mut stream = response.bytes_stream();
    let mut downloaded = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("tile stream failed: {error}"))?;
        let next_len = downloaded.len().saturating_add(chunk.len());
        telemetry.network_bytes_received.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        reserve_session_budget(&telemetry.reserved_session_bytes, chunk.len() as u64, config.maximum_session_download_bytes)
            .map_err(|_| "session download budget exhausted; transfer stopped at the next received chunk".to_string())?;
        if next_len > config.maximum_tile_bytes {
            return Err("tile body exceeded per-tile byte budget".into());
        }
        downloaded.extend_from_slice(&chunk);
    }
    if downloaded.is_empty() {
        return Err("tile response was empty".into());
    }

    if let Some(expected) = expected_hash {
        use sha2::{Digest, Sha256};
        let actual = format!("{:x}", Sha256::digest(&downloaded));
        if actual != expected { return Err("tile SHA-256 response header did not match payload".into()); }
    }

    let shared: Arc<[u8]> = Arc::from(downloaded);
    let parsed = parse_payload_off_thread(Arc::clone(&shared), id.clone(), config.maximum_decoded_tile_bytes, config.maximum_records_per_tile).await?;
    if let Ok(mut cache) = memory_cache.lock() { cache.insert(id.clone(), Arc::clone(&shared)); }
    let disk = disk_cache.clone();
    let disk_key = id.cache_key();
    let owned = shared.to_vec();
    let _ = tokio::task::spawn_blocking(move || disk.write_atomic(&disk_key, &owned)).await;
    Ok(parsed)
}

async fn parse_payload_off_thread(
    bytes: Arc<[u8]>,
    expected_id: TileId,
    maximum_decoded_bytes: usize,
    maximum_records: usize,
) -> Result<Arc<TilePayload>, String> {
    tokio::task::spawn_blocking(move || {
        const ZSTD_FRAME_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
        let decoded = if bytes.starts_with(&ZSTD_FRAME_MAGIC) {
            let decoder = zstd::stream::read::Decoder::new(&bytes[..])
                .map_err(|error| format!("invalid zstd tile stream: {error}"))?;
            let mut limited = decoder.take(maximum_decoded_bytes as u64 + 1);
            let mut decoded = Vec::new();
            limited.read_to_end(&mut decoded).map_err(|error| format!("zstd tile decompression failed: {error}"))?;
            if decoded.len() > maximum_decoded_bytes {
                return Err("decoded tile exceeds uncompressed byte budget".into());
            }
            decoded
        } else {
            if bytes.len() > maximum_decoded_bytes {
                return Err("uncompressed tile exceeds decoded byte budget".into());
            }
            bytes.to_vec()
        };
        let payload: TilePayload = serde_json::from_slice(&decoded).map_err(|error| format!("invalid tile JSON: {error}"))?;
        validate_payload(&payload, &expected_id, maximum_records)?;
        Ok(Arc::new(payload))
    }).await.map_err(|error| format!("tile decode task failed: {error}"))?
}

fn validate_payload(payload: &TilePayload, expected_id: &TileId, maximum_records: usize) -> Result<(), String> {
    if payload.schema_version != 1 { return Err("unsupported tile schema version".into()); }
    if &payload.tile_id != expected_id { return Err("tile response identifier does not match request".into()); }
    if payload.stars.len() > maximum_records { return Err("tile record count exceeds configured budget".into()); }
    if payload.source.trim().is_empty() || payload.reference_frame.trim().is_empty()
        || payload.epoch.trim().is_empty() || payload.units.trim().is_empty() || payload.licence.trim().is_empty() {
        return Err("tile provenance fields must be populated".into());
    }
    if payload.stars.iter().any(|star| star.id.trim().is_empty()
        || !star.x_ly.is_finite() || !star.y_ly.is_finite() || !star.z_ly.is_finite()
        || !star.magnitude.is_finite()) {
        return Err("tile contains an invalid star record".into());
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BudgetExceeded;

fn reserve_session_budget(counter: &AtomicU64, amount: u64, maximum: u64) -> Result<(), BudgetExceeded> {
    let mut current = counter.load(Ordering::Relaxed);
    loop {
        let next = current.checked_add(amount).ok_or(BudgetExceeded)?;
        if next > maximum { return Err(BudgetExceeded); }
        match counter.compare_exchange_weak(current, next, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => return Ok(()),
            Err(actual) => current = actual,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile_id() -> TileId {
        TileId { dataset: "gaia".into(), release: "dr4".into(), level: 4, morton: 12 }
    }

    fn payload() -> TilePayload {
        TilePayload {
            schema_version: 1,
            tile_id: tile_id(),
            source: "test-fixture".into(),
            reference_frame: "ICRS".into(),
            epoch: "J2016.0".into(),
            units: "light-years".into(),
            licence: "test-only".into(),
            content_hash: None,
            stars: vec![TileStar { id: "star-1".into(), x_ly: 1.0, y_ly: 2.0, z_ly: 3.0, magnitude: 4.0 }],
        }
    }

    #[test]
    fn conservative_configuration_is_bounded_and_uses_secure_transport() {
        let config = LoaderConfig::conservative("https://catalogue.example");
        assert!(config.validate().is_ok());
        assert!(LoaderConfig::conservative("http://catalogue.example").validate().is_err());
    }

    #[test]
    fn tile_ids_reject_path_traversal_and_invalid_morton_ranges() {
        let mut id = tile_id();
        id.dataset = "../all".into();
        assert!(id.validate().is_err());
        let mut id = tile_id();
        id.morton = 1_u64 << 13;
        assert!(id.validate().is_err());
    }

    #[test]
    fn tile_payload_requires_provenance_and_finite_positions() {
        let value = payload();
        assert!(validate_payload(&value, &tile_id(), 10).is_ok());
        let mut invalid = payload();
        invalid.stars[0].x_ly = f64::NAN;
        assert!(validate_payload(&invalid, &tile_id(), 10).is_err());
        let mut invalid = payload();
        invalid.licence.clear();
        assert!(validate_payload(&invalid, &tile_id(), 10).is_err());
    }

    #[test]
    fn tile_payload_cannot_exceed_record_limit_or_change_identity() {
        let value = payload();
        assert!(validate_payload(&value, &tile_id(), 0).is_err());
        let mut wrong_id = tile_id();
        wrong_id.morton += 1;
        assert!(validate_payload(&value, &wrong_id, 10).is_err());
    }

    #[test]
    fn concurrent_budget_reservations_never_exceed_session_limit() {
        let used = AtomicU64::new(0);
        assert!(reserve_session_budget(&used, 4, 10).is_ok());
        assert!(reserve_session_budget(&used, 6, 10).is_ok());
        assert!(reserve_session_budget(&used, 1, 10).is_err());
        assert_eq!(used.load(Ordering::Relaxed), 10);
    }

    #[tokio::test]
    async fn zstd_tiles_are_decompressed_with_an_uncompressed_size_limit() {
        let plain = serde_json::to_vec(&payload()).unwrap();
        let compressed = zstd::stream::encode_all(&plain[..], 3).unwrap();
        let decoded = parse_payload_off_thread(
            Arc::from(compressed),
            tile_id(),
            plain.len(),
            10,
        ).await.unwrap();
        assert_eq!(decoded.stars.len(), 1);

        let oversized = zstd::stream::encode_all(&plain[..], 3).unwrap();
        let error = parse_payload_off_thread(
            Arc::from(oversized),
            tile_id(),
            plain.len() - 1,
            10,
        ).await.unwrap_err();
        assert!(error.contains("uncompressed byte budget"));
    }

    #[tokio::test]
    async fn async_loader_fetches_a_tile_without_blocking_the_caller() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let body = serde_json::to_vec(&payload()).unwrap();
        let expected_len = body.len();
        let server_body = body.clone();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0_u8; 2048];
            let _ = socket.read(&mut request).await.unwrap();
            let header = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {expected_len}\r\nConnection: close\r\n\r\n");
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&server_body).await.unwrap();
        });

        let root = std::env::temp_dir().join(format!("galactic-loader-test-{}", std::process::id()));
        let mut config = LoaderConfig::conservative(format!("http://{address}"));
        config.maximum_tile_bytes = 64 * 1024;
        config.maximum_session_download_bytes = 128 * 1024;
        config.disk_cache_bytes = 128 * 1024;
        let loader = TileLoader::spawn(config, root.clone()).unwrap();
        loader.try_request(tile_id()).unwrap();
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match loader.try_recv() {
                    Ok(result) => break result,
                    Err(mpsc::error::TryRecvError::Empty) => tokio::time::sleep(Duration::from_millis(5)).await,
                    Err(mpsc::error::TryRecvError::Disconnected) => panic!("loader result channel disconnected"),
                }
            }
        }).await.unwrap();
        assert_eq!(result.result.unwrap().stars.len(), 1);
        assert_eq!(loader.telemetry().network_bytes_received, expected_len as u64);
        server.await.unwrap();
        drop(loader);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn request_deduplicates_tiles_and_generation_change_cancels_old_work() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let accepted = tokio::time::timeout(Duration::from_secs(2), listener.accept()).await;
            let Ok(Ok((mut socket, _))) = accepted else { return; };
            let mut request = [0_u8; 2048];
            let _ = socket.read(&mut request).await;
            tokio::time::sleep(Duration::from_millis(250)).await;
            let _ = socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}").await;
        });

        let root = std::env::temp_dir().join(format!("galactic-loader-cancel-test-{}", std::process::id()));
        let config = LoaderConfig::conservative(format!("http://{address}"));
        let loader = TileLoader::spawn(config, root.clone()).unwrap();
        let first_generation = loader.try_request(tile_id()).unwrap();
        assert_eq!(loader.try_request(tile_id()), Err(RequestError::Duplicate));
        assert_eq!(loader.advance_generation(), first_generation + 1);

        let result = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match loader.try_recv() {
                    Ok(result) => break result,
                    Err(mpsc::error::TryRecvError::Empty) => tokio::time::sleep(Duration::from_millis(5)).await,
                    Err(mpsc::error::TryRecvError::Disconnected) => panic!("loader result channel disconnected"),
                }
            }
        }).await.unwrap();
        let error = result.result.unwrap_err();
        assert!(error.contains("cancelled") || error.contains("superseded"));
        server.await.unwrap();
        drop(loader);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn async_loader_rejects_payload_over_the_declared_byte_limit() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0_u8; 2048];
            let _ = socket.read(&mut request).await.unwrap();
            let header = "HTTP/1.1 200 OK\r\nContent-Length: 4096\r\nConnection: close\r\n\r\n";
            socket.write_all(header.as_bytes()).await.unwrap();
            let _ = socket.write_all(&vec![b'x'; 4096]).await;
        });

        let root = std::env::temp_dir().join(format!("galactic-loader-limit-test-{}", std::process::id()));
        let mut config = LoaderConfig::conservative(format!("http://{address}"));
        config.maximum_tile_bytes = 1024;
        config.maximum_session_download_bytes = 2048;
        let loader = TileLoader::spawn(config, root.clone()).unwrap();
        loader.try_request(tile_id()).unwrap();
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match loader.try_recv() {
                    Ok(result) => break result,
                    Err(mpsc::error::TryRecvError::Empty) => tokio::time::sleep(Duration::from_millis(5)).await,
                    Err(mpsc::error::TryRecvError::Disconnected) => panic!("loader result channel disconnected"),
                }
            }
        }).await.unwrap();
        assert!(result.result.unwrap_err().contains("Content-Length"));
        server.await.unwrap();
        drop(loader);
        let _ = std::fs::remove_dir_all(root);
    }
}
