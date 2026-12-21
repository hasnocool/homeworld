// main.rs — native Bevy 3D Galactic Navigator demonstration.
use bevy::prelude::*;
use galactic_navigator::astro::{LightYears, PositionLy};
use galactic_navigator::render::{StarLod, lod_for_distance};
use galactic_navigator::spatial::{Bounds3, TileKey};
use galactic_navigator::streaming::{LoaderConfig, TileId, TileLoader};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const CATALOGUE: &str = include_str!("../../data/local-neighbourhood.json");
const PULSAR_SHELL_LY: f64 = 28.0;
const JULIAN_YEAR_SECONDS: f64 = 31_557_600.0;
const MAX_INTERACTIVE_CATALOGUE_ENTITIES: usize = 10_000;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Catalogue { stars: Vec<StarRecord>, pulsars: Vec<PulsarRecord> }

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StarRecord {
    id: String, name: String, kind: String, ra_deg: f64, dec_deg: f64,
    distance_ly: f64, #[serde(default)] display_magnitude: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PulsarRecord {
    id: String, name: String, ra_deg: f64, dec_deg: f64,
    #[serde(default)] bearing_only: bool,
}

#[derive(Component)]
struct StarMarker {
    id: String,
    name: String,
    kind: String,
    position_ly: PositionLy,
    radius_ly: f64,
    base_scale: f32,
    lod: StarLod,
    uses_custom_mesh: bool,
}
#[derive(Component)]
struct Vessel;
#[derive(Component)]
struct MainCamera;
#[derive(Component)]
struct HudText;

#[derive(Resource)]
struct StarAssets {
    high_mesh: Handle<Mesh>,
    medium_mesh: Handle<Mesh>,
    low_mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

impl StarAssets {
    fn mesh_for_lod(&self, lod: StarLod) -> Handle<Mesh> {
        match lod {
            StarLod::High => self.high_mesh.clone(),
            StarLod::Medium => self.medium_mesh.clone(),
            StarLod::Low | StarLod::Culled => self.low_mesh.clone(),
        }
    }
}

#[derive(Resource)]
struct TileLoaderResource(Option<TileLoader>);

#[derive(Resource)]
struct StartupDiagnostics(Instant);

#[derive(Resource, Default)]
struct FrameTelemetry {
    elapsed_seconds: f64,
    samples_ms: Vec<f64>,
}

#[derive(Resource)]
struct NavigationState {
    selected_id: String,
    destination: Option<PositionLy>,
    destination_name: String,
    ship_position: PositionLy,
    flight_start_position: PositionLy,
    travelled_ly: f64,
    ship_clock_years: f64,
    velocity_c: f64,
    time_scale: f64,
    flight_elapsed_years: f64,
    flight_duration_years: f64,
    in_flight: bool,
    paused: bool,
    camera_yaw: f32,
    camera_pitch: f32,
    camera_radius: f32,
    hud_timer: Timer,
}

impl Default for NavigationState {
    fn default() -> Self {
        Self {
            selected_id: "alpha-centauri".into(), destination: None,
            destination_name: "Alpha Centauri".into(), ship_position: PositionLy::ORIGIN, flight_start_position: PositionLy::ORIGIN,
            travelled_ly: 0.0, ship_clock_years: 0.0, velocity_c: 0.05,
            time_scale: 100_000_000.0, flight_elapsed_years: 0.0,
            flight_duration_years: 0.0, in_flight: false, paused: false,
            camera_yaw: 0.65, camera_pitch: 0.45, camera_radius: 27.0,
            hud_timer: Timer::new(Duration::from_millis(100), TimerMode::Repeating),
        }
    }
}

fn main() {
    let tile_loader = create_tile_loader();
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.008, 0.015, 0.032)))
        .insert_resource(TileLoaderResource(tile_loader))
        .insert_resource(StartupDiagnostics(Instant::now()))
        .init_resource::<FrameTelemetry>()
        .init_resource::<NavigationState>()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "Galactic Navigator — Native Bevy Prototype".into(), resolution: (1440,900).into(), ..default() }),
            ..default()
        }))
        .add_systems(Startup, (setup_scene, setup_hud))
        .add_systems(Update, (
            keyboard_controls,
            request_selected_star_tile,
            poll_loaded_tiles,
            select_star_on_click,
            update_flight,
            update_camera,
            update_star_lod,
            update_vessel_transform,
            update_hud,
            draw_navigation_guides,
            capture_frame_telemetry,
        ))
        .run();
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    startup: Res<StartupDiagnostics>,
) {
    let catalogue: Catalogue = serde_json::from_str(CATALOGUE).expect("bundled star fixture must parse");
    commands.spawn((Camera3d::default(), Transform::from_xyz(18.0,-28.0,22.0).looking_at(Vec3::ZERO,Vec3::Z), MainCamera));
    commands.spawn((DirectionalLight { illuminance: 1_000.0, ..default() }, Transform::from_xyz(5.0,-8.0,12.0).looking_at(Vec3::ZERO,Vec3::Z)));

    let high_star_mesh=meshes.add(Sphere::new(0.13).mesh().uv(16, 10));
    let medium_star_mesh=meshes.add(Sphere::new(0.13).mesh().uv(8, 5));
    let low_star_mesh=meshes.add(Sphere::new(0.13).mesh().uv(4, 3));
    let sol_mesh=meshes.add(Sphere::new(0.24));
    let star_material=materials.add(StandardMaterial { base_color:Color::srgb(0.68,0.83,1.0), emissive:LinearRgba::new(0.12,0.24,0.42,1.0), unlit:true, ..default() });
    let sol_material=materials.add(StandardMaterial { base_color:Color::srgb(1.0,0.72,0.38), emissive:LinearRgba::new(0.8,0.34,0.08,1.0), unlit:true, ..default() });
    let selected_material=materials.add(StandardMaterial { base_color:Color::srgb(0.28,0.95,1.0), emissive:LinearRgba::new(0.1,0.65,0.8,1.0), unlit:true, ..default() });
    commands.insert_resource(StarAssets {
        high_mesh: high_star_mesh.clone(),
        medium_mesh: medium_star_mesh.clone(),
        low_mesh: low_star_mesh.clone(),
        material: star_material.clone(),
    });

    let fixture_star_count = catalogue.stars.len();
    for star in catalogue.stars {
        let position=PositionLy::from_equatorial(star.ra_deg,star.dec_deg,LightYears(star.distance_ly)).expect("fixture coordinates must be valid");
        let is_sol=star.id=="sol";
        let radius=if is_sol {0.24} else {(0.17-star.display_magnitude.max(0.0)*0.003).clamp(0.07,0.16)};
        let lod = lod_for_distance(position.distance_to(PositionLy::ORIGIN).0);
        let uses_custom_mesh = is_sol;
        let mesh = if is_sol { sol_mesh.clone() } else {
            match lod {
                StarLod::High => high_star_mesh.clone(),
                StarLod::Medium => medium_star_mesh.clone(),
                StarLod::Low | StarLod::Culled => low_star_mesh.clone(),
            }
        };
        let material=if is_sol {sol_material.clone()} else if star.id=="alpha-centauri" {selected_material.clone()} else {star_material.clone()};
        let base_scale = if is_sol { 1.0 } else { (1.0 - star.display_magnitude.max(-5.0) as f32 * 0.006).clamp(0.55, 1.35) };
        let transform = Transform::from_translation(to_vec3(position))
            .with_scale(Vec3::splat(base_scale * lod.scale()));
        commands.spawn((Mesh3d(mesh),MeshMaterial3d(material),transform,Visibility::Inherited,StarMarker {
            id:star.id,name:star.name,kind:star.kind,position_ly:position,radius_ly:radius as f64,base_scale,lod,uses_custom_mesh,
        }));
    }

    spawn_profile_stars(
        &mut commands,
        &high_star_mesh,
        &medium_star_mesh,
        &low_star_mesh,
        &star_material,
        MAX_INTERACTIVE_CATALOGUE_ENTITIES.saturating_sub(fixture_star_count),
    );

    let pulsar_material=materials.add(StandardMaterial { base_color:Color::srgb(1.0,0.67,0.30),emissive:LinearRgba::new(0.7,0.3,0.06,1.0),unlit:true,..default() });
    let pulsar_mesh=meshes.add(Sphere::new(0.11));
    for pulsar in catalogue.pulsars {
        let direction=PositionLy::from_equatorial(pulsar.ra_deg,pulsar.dec_deg,LightYears(PULSAR_SHELL_LY)).expect("pulsar direction valid");
        commands.spawn((Mesh3d(pulsar_mesh.clone()),MeshMaterial3d(pulsar_material.clone()),Transform::from_translation(to_vec3(direction)),
            Name::new(format!("{} · {}{}",pulsar.id,pulsar.name,if pulsar.bearing_only {" · bearing only"} else {""}))));
    }

    let vessel_material=materials.add(StandardMaterial { base_color:Color::srgb(0.20,0.94,0.95),emissive:LinearRgba::new(0.05,0.75,0.85,1.0),metallic:0.35,perceptual_roughness:0.3,..default() });
    commands.spawn((Mesh3d(meshes.add(Cone::new(0.28,0.95))),MeshMaterial3d(vessel_material),Transform::default(),Vessel,Name::new("UNS Pathfinder-01")));
    commands.insert_resource(AmbientLight { color:Color::srgb(0.35,0.48,0.68),brightness:75.0,..default() });
    bevy::log::info!("scene setup completed in {:.2} ms", startup.0.elapsed().as_secs_f64() * 1000.0);
}

fn setup_hud(mut commands: Commands) {
    commands.spawn((Text::new("GALACTIC NAVIGATOR / NATIVE BEVY\nLoading navigation telemetry..."),
        TextFont {font_size:16.0,..default()},TextColor(Color::srgb(0.63,0.86,0.94)),
        Node {position_type:PositionType::Absolute,top:px(18),left:px(20),..default()},HudText));
    commands.spawn((Text::new("ARROWS: ORBIT   +/-: ZOOM   CLICK STAR: SELECT   SPACE: BURN/PAUSE   1-4: TIME SCALE"),
        TextFont {font_size:12.0,..default()},TextColor(Color::srgb(0.55,0.69,0.79)),
        Node {position_type:PositionType::Absolute,bottom:px(18),left:px(20),..default()}));
}

fn keyboard_controls(keys:Res<ButtonInput<KeyCode>>,mut state:ResMut<NavigationState>,stars:Query<&StarMarker>) {
    let turn=0.9/60.0;
    if keys.pressed(KeyCode::ArrowLeft){state.camera_yaw-=turn;}
    if keys.pressed(KeyCode::ArrowRight){state.camera_yaw+=turn;}
    if keys.pressed(KeyCode::ArrowUp){state.camera_pitch=(state.camera_pitch+turn).clamp(0.08,1.48);}
    if keys.pressed(KeyCode::ArrowDown){state.camera_pitch=(state.camera_pitch-turn).clamp(0.08,1.48);}
    if keys.just_pressed(KeyCode::Equal)||keys.just_pressed(KeyCode::NumpadAdd){state.camera_radius=(state.camera_radius*0.88).max(1.5);}
    if keys.just_pressed(KeyCode::Minus)||keys.just_pressed(KeyCode::NumpadSubtract){state.camera_radius=(state.camera_radius*1.12).min(100.0);}
    if keys.just_pressed(KeyCode::Digit1){state.time_scale=1.0;}
    if keys.just_pressed(KeyCode::Digit2){state.time_scale=10_000.0;}
    if keys.just_pressed(KeyCode::Digit3){state.time_scale=1_000_000.0;}
    if keys.just_pressed(KeyCode::Digit4){state.time_scale=100_000_000.0;}
    if keys.just_pressed(KeyCode::Space) {
        if state.in_flight {state.paused=!state.paused;}
        else if let Some(destination)=state.destination {
            let distance=state.ship_position.distance_to(destination).0;
            if distance>1e-9 {state.flight_duration_years=distance/state.velocity_c;state.flight_elapsed_years=0.0;state.flight_start_position=state.ship_position;state.in_flight=true;state.paused=false;}
        }
    }
    if state.destination.is_none() {
        if let Some(star)=stars.iter().find(|s|s.id==state.selected_id) {
            state.destination=Some(star.position_ly);state.destination_name=star.name.clone();
        }
    }
}

fn select_star_on_click(buttons:Res<ButtonInput<MouseButton>>,windows:Query<&Window,With<bevy::window::PrimaryWindow>>,
    cameras:Query<(&Camera,&GlobalTransform),With<MainCamera>>,stars:Query<&StarMarker>,mut state:ResMut<NavigationState>) {
    if !buttons.just_pressed(MouseButton::Left){return;}
    let Ok(window)=windows.single() else{return;};
    let Some(cursor)=window.cursor_position() else{return;};
    let Ok((camera,camera_transform))=cameras.single() else{return;};
    let Ok(ray)=camera.viewport_to_world(camera_transform,cursor) else{return;};
    let mut nearest:Option<(&StarMarker,f32)>=None;
    for star in &stars {
        let center=to_vec3(star.position_ly);
        let offset=center-ray.origin;
        let along=offset.dot(*ray.direction);
        if along<0.0{continue;}
        let miss=(ray.origin+*ray.direction*along).distance(center);
        if star.lod != StarLod::Culled && miss<=(star.radius_ly as f32*2.8).max(0.24)&&nearest.is_none_or(|(_,best)|along<best){nearest=Some((star,along));}
    }
    if let Some((star,_))=nearest {
        state.selected_id=star.id.clone();state.destination=Some(star.position_ly);state.destination_name=star.name.clone();
        state.in_flight=false;state.paused=false;
    }
}

fn update_flight(time:Res<Time>,mut state:ResMut<NavigationState>) {
    if !state.in_flight||state.paused{return;}
    let Some(destination)=state.destination else{return;};
    let simulated_years=time.delta_secs_f64()*state.time_scale/JULIAN_YEAR_SECONDS;
    let step_years=simulated_years.min((state.flight_duration_years-state.flight_elapsed_years).max(0.0));
    state.flight_elapsed_years+=step_years;state.ship_clock_years+=step_years;
    let progress=(state.flight_elapsed_years/state.flight_duration_years).clamp(0.0,1.0);
    let next=state.flight_start_position.lerp(destination,progress);
    state.travelled_ly+=state.ship_position.distance_to(next).0;state.ship_position=next;
    if progress>=1.0{state.ship_position=destination;state.in_flight=false;state.paused=false;}
}

fn update_star_lod(
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    mut stars: Query<(&mut Mesh3d, &mut Transform, &mut Visibility, &mut StarMarker)>,
    assets: Res<StarAssets>,
) {
    let Ok(camera) = cameras.single() else { return; };
    let camera_position = camera.translation();
    for (mut mesh, mut transform, mut visibility, mut star) in &mut stars {
        let distance = camera_position.distance(to_vec3(star.position_ly)) as f64;
        let lod = lod_for_distance(distance);
        if star.lod == lod { continue; }
        star.lod = lod;
        if !star.uses_custom_mesh {
            mesh.0 = assets.mesh_for_lod(lod);
        }
        transform.scale = Vec3::splat(star.base_scale * lod.scale());
        *visibility = if lod == StarLod::Culled { Visibility::Hidden } else { Visibility::Inherited };
    }
}

fn update_camera(state:Res<NavigationState>,mut cameras:Query<&mut Transform,With<MainCamera>>) {
    let Ok(mut transform)=cameras.single_mut() else{return;};
    let target=to_vec3(state.ship_position);
    let horizontal=state.camera_radius*state.camera_pitch.cos();
    transform.translation=target+Vec3::new(horizontal*state.camera_yaw.cos(),horizontal*state.camera_yaw.sin(),state.camera_radius*state.camera_pitch.sin());
    transform.look_at(target,Vec3::Z);
}

fn update_vessel_transform(state:Res<NavigationState>,mut vessel:Query<&mut Transform,With<Vessel>>) {
    let Ok(mut transform)=vessel.single_mut() else{return;};
    transform.translation=to_vec3(state.ship_position);
    if let Some(destination)=state.destination {
        let direction=to_vec3(destination)-transform.translation;
        if direction.length_squared()>1e-8{transform.rotation=Quat::from_rotation_arc(Vec3::Y,direction.normalize());}
    }
}

fn update_hud(time:Res<Time>,mut state:ResMut<NavigationState>,mut text:Query<&mut Text,With<HudText>>,stars:Query<&StarMarker>) {
    state.hud_timer.tick(time.delta());
    if !state.hud_timer.just_finished(){return;}
    let Ok(mut text)=text.single_mut() else{return;};
    let remaining=state.destination.map(|d|state.ship_position.distance_to(d).0).unwrap_or_default();
    let selected_kind=stars.iter().find(|star|star.id==state.selected_id).map(|star|star.kind.as_str()).unwrap_or("Unknown classification");
    let mode=if state.in_flight&&state.paused{"PAUSED"}else if state.in_flight{"IN TRANSIT"}else if remaining<1e-8{"ARRIVED"}else{"READY"};
    let visible_stars = stars.iter().filter(|star| star.lod != StarLod::Culled).count();
    **text=format!(
        "GALACTIC NAVIGATOR / NATIVE BEVY 0.20\nVESSEL UNS PATHFINDER-01   STATUS {mode}\nDESTINATION {}   RANGE {:.3} LY / {:.3} PC\nRANGE IN AU {:.0}   CRUISE {:.3} c\nPOSITION [{:.3}, {:.3}, {:.3}] LY\nTRAVELLED {:.3} LY   SHIP CLOCK {:.3} YR\nTRANSIT {:.2} YR   TIME SCALE {:.0}x\nVISIBLE STARS {} / INTERACTIVE LIMIT {}\nSELECTED STAR {}  /  {}",
        state.destination_name,remaining,remaining/3.261563777,remaining*63_241.07708426628,state.velocity_c,
        state.ship_position.x,state.ship_position.y,state.ship_position.z,state.travelled_ly,state.ship_clock_years,
        state.flight_duration_years,state.time_scale,visible_stars,MAX_INTERACTIVE_CATALOGUE_ENTITIES,state.selected_id,selected_kind
    ).into();
}

fn draw_navigation_guides(mut gizmos:Gizmos,state:Res<NavigationState>,stars:Query<&StarMarker>) {
    gizmos.grid(Isometry3d::IDENTITY,UVec2::splat(40),Vec2::splat(1.0),Color::srgba(0.18,0.42,0.58,0.20));
    gizmos.line(Vec3::ZERO,Vec3::X*18.0,Color::srgb(0.25,0.55,0.72));
    gizmos.line(Vec3::ZERO,Vec3::Y*18.0,Color::srgb(0.20,0.42,0.65));
    gizmos.line(Vec3::ZERO,Vec3::Z*18.0,Color::srgb(0.42,0.55,0.80));
    for star in &stars {
        if star.id==state.selected_id && star.lod != StarLod::Culled {
            gizmos.circle(Isometry3d::new(to_vec3(star.position_ly),Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                (star.radius_ly as f32*2.2).max(0.35),Color::srgb(0.25,0.9,0.95));
        }
    }
    if let Some(destination)=state.destination {
        gizmos.line(to_vec3(state.ship_position),to_vec3(destination),Color::srgba(0.25,0.85,0.9,0.85));
    }
}

fn to_vec3(position:PositionLy)->Vec3 {Vec3::new(position.x as f32,position.y as f32,position.z as f32)}


fn spawn_profile_stars(
    commands: &mut Commands,
    high_mesh: &Handle<Mesh>,
    medium_mesh: &Handle<Mesh>,
    low_mesh: &Handle<Mesh>,
    material: &Handle<StandardMaterial>,
    maximum: usize,
) {
    let requested = std::env::var("GALACTIC_PROFILE_STAR_COUNT")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let count = requested.min(maximum);
    if count == 0 { return; }

    let mut random = 0xA57A_2026_1220_5EED_u64;
    for index in 0..count {
        let shell_distance = match index % 3 {
            0 => 2.0 + next_profile_random(&mut random) * 9.5,
            1 => 12.0 + next_profile_random(&mut random) * 67.5,
            _ => 80.0 + next_profile_random(&mut random) * 419.0,
        };
        let z_direction = next_profile_random(&mut random) * 2.0 - 1.0;
        let azimuth = next_profile_random(&mut random) * std::f64::consts::TAU;
        let planar = (1.0 - z_direction * z_direction).sqrt();
        let position = PositionLy {
            x: shell_distance * planar * azimuth.cos(),
            y: shell_distance * planar * azimuth.sin(),
            z: shell_distance * z_direction,
        };
        let lod = lod_for_distance(position.distance_to(PositionLy::ORIGIN).0);
        let mesh = match lod {
            StarLod::High => high_mesh.clone(),
            StarLod::Medium => medium_mesh.clone(),
            StarLod::Low | StarLod::Culled => low_mesh.clone(),
        };
        let base_scale = 0.045_f32;
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(to_vec3(position)).with_scale(Vec3::splat(base_scale * lod.scale())),
            Visibility::Inherited,
            StarMarker {
                id: format!("profile-star-{index:05}"),
                name: format!("Profile Star {index:05}"),
                kind: "Deterministic synthetic performance fixture".into(),
                position_ly: position,
                radius_ly: f64::from(base_scale),
                base_scale,
                lod,
                uses_custom_mesh: false,
            },
        ));
    }

    bevy::log::info!(
        "spawned {count} deterministic synthetic profile stars; requested {requested}; total interactive star cap {MAX_INTERACTIVE_CATALOGUE_ENTITIES}"
    );
}

fn next_profile_random(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state as f64) / (u64::MAX as f64)
}

fn create_tile_loader() -> Option<TileLoader> {
    let base_url = std::env::var("GALACTIC_TILE_BASE_URL").ok()?;
    let config = LoaderConfig::conservative(base_url);
    let cache_root = std::env::var_os("GALACTIC_TILE_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("cache/astronomy"));
    match TileLoader::spawn(config, cache_root) {
        Ok(loader) => {
            eprintln!("Tile service configured; no catalogue request will be made until T is pressed.");
            Some(loader)
        }
        Err(error) => {
            eprintln!("Tile service disabled: {error}");
            None
        }
    }
}

fn request_selected_star_tile(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<NavigationState>,
    stars: Query<&StarMarker>,
    loader: Res<TileLoaderResource>,
) {
    if !keys.just_pressed(KeyCode::KeyT) { return; }
    let Some(loader) = loader.0.as_ref() else {
        bevy::log::warn!("No tile service configured. Set GALACTIC_TILE_BASE_URL to enable on-demand tile requests.");
        return;
    };
    let Some(star) = stars.iter().find(|star| star.id == state.selected_id) else { return; };
    let bounds = Bounds3::new(
        PositionLy { x: -100_000.0, y: -100_000.0, z: -100_000.0 },
        PositionLy { x: 100_000.0, y: 100_000.0, z: 100_000.0 },
    ).expect("static tile bounds must be valid");
    let level = 12;
    let Ok(key) = TileKey::for_position(bounds, level, star.position_ly) else {
        bevy::log::warn!("Selected star falls outside the configured catalogue tiling bounds.");
        return;
    };
    let id = TileId {
        dataset: std::env::var("GALACTIC_TILE_DATASET").unwrap_or_else(|_| "gaia".into()),
        release: std::env::var("GALACTIC_TILE_RELEASE").unwrap_or_else(|_| "dr4".into()),
        level,
        morton: key.morton,
    };
    loader.advance_generation();
    match loader.try_request(id) {
        Ok(generation) => bevy::log::info!("queued selected region tile in view generation {generation}"),
        Err(error) => bevy::log::warn!("tile request not queued: {error:?}"),
    }
}

fn poll_loaded_tiles(
    mut commands: Commands,
    loader: Res<TileLoaderResource>,
    assets: Option<Res<StarAssets>>,
    state: Res<NavigationState>,
    stars: Query<&StarMarker>,
) {
    let (Some(loader), Some(assets)) = (loader.0.as_ref(), assets) else { return; };
    let mut existing = stars.iter().map(|star| star.id.clone()).collect::<HashSet<_>>();
    let mut available = MAX_INTERACTIVE_CATALOGUE_ENTITIES.saturating_sub(existing.len());
    while let Ok(message) = loader.try_recv() {
        let payload = match message.result {
            Ok(payload) => payload,
            Err(error) => {
                bevy::log::warn!("tile {} was not loaded: {error}", message.id.cache_key());
                continue;
            }
        };
        if message.generation != loader.current_generation() {
            bevy::log::debug!("discarding stale tile result from generation {}", message.generation);
            continue;
        }
        let mut inserted = 0_usize;
        for star in &payload.stars {
            if available == 0 { break; }
            if !existing.insert(star.id.clone()) { continue; }
            let position = PositionLy { x: star.x_ly, y: star.y_ly, z: star.z_ly };
            let distance = position.distance_to(state.ship_position).0;
            let lod = lod_for_distance(distance);
            if lod == StarLod::Culled { continue; }
            let radius = (0.16 - f64::from(star.magnitude.max(-5.0)) * 0.003).clamp(0.025, 0.2) as f32;
            commands.spawn((
                Mesh3d(assets.mesh_for_lod(lod)),
                MeshMaterial3d(assets.material.clone()),
                Transform::from_translation(to_vec3(position)).with_scale(Vec3::splat(radius * lod.scale())),
                Visibility::Inherited,
                StarMarker {
                    id: star.id.clone(),
                    name: star.id.clone(),
                    kind: "Catalogue source".into(),
                    position_ly: position,
                    radius_ly: f64::from(radius),
                    base_scale: radius,
                    lod,
                    uses_custom_mesh: false,
                },
            ));
            inserted += 1;
            available -= 1;
        }
        bevy::log::info!(
            "tile {} added {} interactive stars ({} slots remain)",
            message.id.cache_key(), inserted, available
        );
        if available == 0 {
            bevy::log::warn!("interactive catalogue entity limit reached; remaining tile records were not materialized as ECS entities");
        }
    }
}

fn capture_frame_telemetry(time: Res<Time>, mut telemetry: ResMut<FrameTelemetry>) {
    let frame_ms = time.delta_secs_f64() * 1000.0;
    if frame_ms.is_finite() && frame_ms >= 0.0 {
        telemetry.samples_ms.push(frame_ms);
    }
    telemetry.elapsed_seconds += time.delta_secs_f64();
    if telemetry.elapsed_seconds < 5.0 || telemetry.samples_ms.is_empty() { return; }
    telemetry.samples_ms.sort_by(f64::total_cmp);
    let count = telemetry.samples_ms.len();
    let average = telemetry.samples_ms.iter().sum::<f64>() / count as f64;
    let p95_index = ((count as f64 * 0.95).ceil() as usize).saturating_sub(1).min(count - 1);
    let p95 = telemetry.samples_ms[p95_index];
    let fps = if average > 0.0 { 1000.0 / average } else { 0.0 };
    bevy::log::info!("frame telemetry: frames={} avg={:.2}ms p95={:.2}ms avg_fps={:.1}", count, average, p95, fps);
    telemetry.samples_ms.clear();
    telemetry.elapsed_seconds = 0.0;
}
