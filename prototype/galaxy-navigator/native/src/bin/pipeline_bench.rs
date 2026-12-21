// pipeline_bench.rs — deterministic CPU/data-path benchmark (does not open a GPU window).
use galactic_navigator::astro::PositionLy;
use galactic_navigator::render::{StarInstance, StarInstanceBatches};
use galactic_navigator::spatial::{Bounds3, SpatialTileIndex};
use serde_json::Value;
use std::fs;
use std::time::Instant;

const FIXTURE: &str = include_str!("../../../data/local-neighbourhood.json");

fn next_random(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state as f64) / (u64::MAX as f64)
}

fn rss_high_water_kib() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        let value = line.strip_prefix("VmHWM:")?.split_whitespace().next()?;
        value.parse().ok()
    })
}

fn percentile(samples: &mut [f64], percentile: f64) -> Option<f64> {
    if samples.is_empty() { return None; }
    samples.sort_by(f64::total_cmp);
    let index = ((samples.len() as f64 * percentile).ceil() as usize).saturating_sub(1).min(samples.len() - 1);
    Some(samples[index])
}

fn main() {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let record_count = if smoke { 25_000 } else { 250_000 };
    let started = Instant::now();
    let parsed: Value = serde_json::from_str(FIXTURE).expect("local fixture must remain valid JSON");
    let fixture_parse_ms = started.elapsed().as_secs_f64() * 1000.0;
    let fixture_stars = parsed.get("stars").and_then(Value::as_array).map_or(0, Vec::len);

    let bounds = Bounds3::new(
        PositionLy { x: -1_000.0, y: -1_000.0, z: -1_000.0 },
        PositionLy { x: 1_000.0, y: 1_000.0, z: 1_000.0 },
    ).expect("benchmark bounds must be valid");
    let mut index = SpatialTileIndex::new(bounds, 7).expect("benchmark level must be supported");
    let mut batches = StarInstanceBatches::default();
    let mut random = 0x8f3d_9a7c_42b1_6e05_u64;

    let build_started = Instant::now();
    for id in 0..record_count {
        let position = PositionLy {
            x: next_random(&mut random) * 1_900.0 - 950.0,
            y: next_random(&mut random) * 1_900.0 - 950.0,
            z: next_random(&mut random) * 1_900.0 - 950.0,
        };
        index.insert(position, id).expect("generated point is within bounds");
        batches.push(position.distance_to(PositionLy::ORIGIN).0, StarInstance {
            position: [position.x as f32, position.y as f32, position.z as f32],
            radius: 0.04,
            color: [0.65, 0.82, 1.0, 1.0],
        });
    }
    let index_build_ms = build_started.elapsed().as_secs_f64() * 1000.0;

    let mut query_samples = Vec::with_capacity(128);
    let mut query_results = 0_usize;
    for _ in 0..128 {
        let center = PositionLy {
            x: next_random(&mut random) * 1_600.0 - 800.0,
            y: next_random(&mut random) * 1_600.0 - 800.0,
            z: next_random(&mut random) * 1_600.0 - 800.0,
        };
        let query_started = Instant::now();
        let matches = index.query_radius(center, 60.0, 4_096).expect("query candidate budget must be respected");
        query_samples.push(query_started.elapsed().as_secs_f64() * 1000.0);
        query_results += matches.len();
    }
    let query_p50_ms = percentile(&mut query_samples, 0.50).unwrap_or_default();
    let query_p95_ms = percentile(&mut query_samples, 0.95).unwrap_or_default();

    let output = serde_json::json!({
        "benchmark": "galactic-navigator-data-pipeline",
        "mode": if smoke { "smoke" } else { "full" },
        "fixture_parse_ms": fixture_parse_ms,
        "fixture_star_count": fixture_stars,
        "synthetic_records": record_count,
        "spatial_index": {
            "level": 7,
            "tile_count": index.tile_count(),
            "record_count": index.len(),
            "build_ms": index_build_ms,
            "radius_query_count": query_samples.len(),
            "radius_query_results_total": query_results,
            "query_p50_ms": query_p50_ms,
            "query_p95_ms": query_p95_ms
        },
        "lod_and_instance_packing": {
            "high_lod": batches.high.len(),
            "medium_lod": batches.medium.len(),
            "low_lod": batches.low.len(),
            "visible_instances": batches.visible_count(),
            "estimated_instance_payload_bytes": batches.estimated_gpu_bytes()
        },
        "offline_transfer_bytes": 0,
        "process_rss_high_water_kib": rss_high_water_kib(),
        "frame_time_ms": null,
        "notes": "Headless CPU benchmark. GPU frame time is measured by the windowed Bevy runtime telemetry, not inferred here."
    });
    println!("{}", serde_json::to_string_pretty(&output).unwrap());
}
