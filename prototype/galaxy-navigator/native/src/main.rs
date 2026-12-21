// main.rs — native Bevy 3D Galactic Navigator demonstration.
mod astro;

use astro::{LightYears, PositionLy};
use bevy::prelude::*;
use serde::Deserialize;
use std::time::Duration;

const CATALOGUE: &str = include_str!("../../data/local-neighbourhood.json");
const PULSAR_SHELL_LY: f64 = 28.0;
const JULIAN_YEAR_SECONDS: f64 = 31_557_600.0;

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
struct StarMarker { id: String, name: String, kind: String, position_ly: PositionLy, radius_ly: f64 }
#[derive(Component)]
struct Vessel;
#[derive(Component)]
struct MainCamera;
#[derive(Component)]
struct HudText;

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
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.008, 0.015, 0.032)))
        .init_resource::<NavigationState>()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window { title: "Galactic Navigator — Native Bevy Prototype".into(), resolution: (1440,900).into(), ..default() }),
            ..default()
        }))
        .add_systems(Startup, (setup_scene, setup_hud))
        .add_systems(Update, (keyboard_controls, select_star_on_click, update_flight, update_camera, update_vessel_transform, update_hud, draw_navigation_guides))
        .run();
}

fn setup_scene(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let catalogue: Catalogue = serde_json::from_str(CATALOGUE).expect("bundled star fixture must parse");
    commands.spawn((Camera3d::default(), Transform::from_xyz(18.0,-28.0,22.0).looking_at(Vec3::ZERO,Vec3::Z), MainCamera));
    commands.spawn((DirectionalLight { illuminance: 1_000.0, ..default() }, Transform::from_xyz(5.0,-8.0,12.0).looking_at(Vec3::ZERO,Vec3::Z)));

    let star_mesh=meshes.add(Sphere::new(0.13));
    let sol_mesh=meshes.add(Sphere::new(0.24));
    let star_material=materials.add(StandardMaterial { base_color:Color::srgb(0.68,0.83,1.0), emissive:LinearRgba::new(0.12,0.24,0.42,1.0), unlit:true, ..default() });
    let sol_material=materials.add(StandardMaterial { base_color:Color::srgb(1.0,0.72,0.38), emissive:LinearRgba::new(0.8,0.34,0.08,1.0), unlit:true, ..default() });
    let selected_material=materials.add(StandardMaterial { base_color:Color::srgb(0.28,0.95,1.0), emissive:LinearRgba::new(0.1,0.65,0.8,1.0), unlit:true, ..default() });

    for star in catalogue.stars {
        let position=PositionLy::from_equatorial(star.ra_deg,star.dec_deg,LightYears(star.distance_ly)).expect("fixture coordinates must be valid");
        let is_sol=star.id=="sol";
        let radius=if is_sol {0.24} else {(0.17-star.display_magnitude.max(0.0)*0.003).clamp(0.07,0.16)};
        let mesh=if is_sol {sol_mesh.clone()} else {star_mesh.clone()};
        let material=if is_sol {sol_material.clone()} else if star.id=="alpha-centauri" {selected_material.clone()} else {star_material.clone()};
        commands.spawn((Mesh3d(mesh),MeshMaterial3d(material),Transform::from_translation(to_vec3(position)),StarMarker {
            id:star.id,name:star.name,kind:star.kind,position_ly:position,radius_ly:radius as f64,
        }));
    }

    let pulsar_material=materials.add(StandardMaterial { base_color:Color::srgb(1.0,0.67,0.30),emissive:LinearRgba::new(0.7,0.3,0.06,1.0),unlit:true,..default() });
    for pulsar in catalogue.pulsars {
        let direction=PositionLy::from_equatorial(pulsar.ra_deg,pulsar.dec_deg,LightYears(PULSAR_SHELL_LY)).expect("pulsar direction valid");
        commands.spawn((Mesh3d(meshes.add(Sphere::new(0.11))),MeshMaterial3d(pulsar_material.clone()),Transform::from_translation(to_vec3(direction)),
            Name::new(format!("{} · {}{}",pulsar.id,pulsar.name,if pulsar.bearing_only {" · bearing only"} else {""}))));
    }

    let vessel_material=materials.add(StandardMaterial { base_color:Color::srgb(0.20,0.94,0.95),emissive:LinearRgba::new(0.05,0.75,0.85,1.0),metallic:0.35,perceptual_roughness:0.3,..default() });
    commands.spawn((Mesh3d(meshes.add(Cone::new(0.28,0.95))),MeshMaterial3d(vessel_material),Transform::default(),Vessel,Name::new("UNS Pathfinder-01")));
    commands.insert_resource(AmbientLight { color:Color::srgb(0.35,0.48,0.68),brightness:75.0,..default() });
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
        if miss<=(star.radius_ly as f32*2.8).max(0.24)&&nearest.is_none_or(|(_,best)|along<best){nearest=Some((star,along));}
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
    **text=format!(
        "GALACTIC NAVIGATOR / NATIVE BEVY 0.20\nVESSEL UNS PATHFINDER-01   STATUS {mode}\nDESTINATION {}   RANGE {:.3} LY / {:.3} PC\nRANGE IN AU {:.0}   CRUISE {:.3} c\nPOSITION [{:.3}, {:.3}, {:.3}] LY\nTRAVELLED {:.3} LY   SHIP CLOCK {:.3} YR\nTRANSIT {:.2} YR   TIME SCALE {:.0}x\nSELECTED STAR {}  /  {}",
        state.destination_name,remaining,remaining/3.261563777,remaining*63_241.07708426628,state.velocity_c,
        state.ship_position.x,state.ship_position.y,state.ship_position.z,state.travelled_ly,state.ship_clock_years,
        state.flight_duration_years,state.time_scale,state.selected_id,selected_kind
    ).into();
}

fn draw_navigation_guides(mut gizmos:Gizmos,state:Res<NavigationState>,stars:Query<&StarMarker>) {
    gizmos.grid(Isometry3d::IDENTITY,UVec2::splat(40),Vec2::splat(1.0),Color::srgba(0.18,0.42,0.58,0.20));
    gizmos.line(Vec3::ZERO,Vec3::X*18.0,Color::srgb(0.25,0.55,0.72));
    gizmos.line(Vec3::ZERO,Vec3::Y*18.0,Color::srgb(0.20,0.42,0.65));
    gizmos.line(Vec3::ZERO,Vec3::Z*18.0,Color::srgb(0.42,0.55,0.80));
    for star in &stars {
        if star.id==state.selected_id {
            gizmos.circle(Isometry3d::new(to_vec3(star.position_ly),Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                (star.radius_ly as f32*2.2).max(0.35),Color::srgb(0.25,0.9,0.95));
        }
    }
    if let Some(destination)=state.destination {
        gizmos.line(to_vec3(state.ship_position),to_vec3(destination),Color::srgba(0.25,0.85,0.9,0.85));
    }
}

fn to_vec3(position:PositionLy)->Vec3 {Vec3::new(position.x as f32,position.y as f32,position.z as f32)}
