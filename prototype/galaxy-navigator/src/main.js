// main.js — interactive Three.js local-star navigation renderer.
import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { SECONDS_PER_JULIAN_YEAR, equatorialDirection, equatorialToCartesian, lightYearsToAu, lightYearsToParsecs, transitYears } from "./astro.js";

const $ = (id) => document.getElementById(id);
const TIME_SCALES = [1, 10, 100, 1_000, 10_000, 100_000, 1_000_000, 10_000_000, 100_000_000, 1_000_000_000];
const PULSAR_SHELL_LY = 29; // Display shell only; not a pulsar range measurement.
const ui = Object.fromEntries([
  "viewport", "render-error", "star-count", "destination-select", "destination-name", "destination-sub",
  "destination-ly", "destination-pc", "destination-au", "star-list", "set-course", "focus-star", "ship-state",
  "ship-position", "ship-velocity", "ship-travelled", "ship-clock", "speed-range", "speed-value", "time-range",
  "time-value", "travel-button", "pause-button", "flight-progress", "flight-progress-label", "flight-duration",
  "pulsar-list", "hud-coordinates", "camera-readout",
].map((id) => [id.replaceAll("-", "_"), $(id)]));

let catalog, scene, camera, renderer, controls, grid, ship, shipLight, routeLine, raycaster;
let selectedStar;
let starObjects = [];
let labels = [];
let pulsarLabels = [];
let shipPosition = new THREE.Vector3();
let flight = null;
let running = false;
let totalTravelledLy = 0;
let shipClockYears = 0;
let previousFrame = performance.now();
let pointerDown = null;

function cartesian(star) {
  return equatorialToCartesian({ raDeg: star.raDeg, decDeg: star.decDeg, distanceLy: star.distanceLy });
}

function addLabel(text, className = "star-label") {
  const node = document.createElement("div");
  node.className = className;
  node.textContent = text;
  ui.viewport.appendChild(node);
  return node;
}

function addStar(star) {
  const p = cartesian(star);
  const radius = star.id === "sol" ? 0.29 : Math.max(0.075, 0.14 - Math.min(star.displayMagnitude ?? 8, 14) * 0.0035);
  const mesh = new THREE.Mesh(new THREE.SphereGeometry(radius, 12, 10), new THREE.MeshBasicMaterial({ color: star.id === "sol" ? 0xffd99a : 0xc9e8ff }));
  mesh.position.set(p.x, p.y, p.z);
  mesh.userData.star = star;
  scene.add(mesh);
  starObjects.push(mesh);
  const halo = new THREE.Sprite(new THREE.SpriteMaterial({ color: star.id === "sol" ? 0xffc77b : 0x8ecfff, opacity: 0.19, transparent: true, depthWrite: false }));
  halo.position.copy(mesh.position);
  halo.scale.setScalar(star.id === "sol" ? 1.1 : 0.55);
  scene.add(halo);
  labels.push({ node: addLabel(star.name), object: mesh, star });
}

function addPulsars() {
  const group = new THREE.Group();
  catalog.pulsars.forEach((pulsar) => {
    const dir = equatorialDirection(pulsar);
    const markerPosition = new THREE.Vector3(dir.x, dir.y, dir.z).multiplyScalar(PULSAR_SHELL_LY);
    group.add(new THREE.Line(
      new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), markerPosition]),
      new THREE.LineBasicMaterial({ color: 0x9f7441, transparent: true, opacity: 0.2 }),
    ));
    const marker = new THREE.Group();
    marker.add(new THREE.Mesh(new THREE.SphereGeometry(0.12, 10, 8), new THREE.MeshBasicMaterial({ color: 0xeabf78 })));
    marker.add(new THREE.Mesh(new THREE.TorusGeometry(0.25, 0.012, 4, 24), new THREE.MeshBasicMaterial({ color: 0xd9a85f })));
    marker.position.copy(markerPosition);
    group.add(marker);
    pulsarLabels.push({ node: addLabel(pulsar.name, "star-label pulsar-label"), object: marker });
  });
  scene.add(group);
}

function addGrid() {
  grid = new THREE.Group();
  const plane = new THREE.GridHelper(50, 25, 0x31536b, 0x1c3447);
  plane.material.transparent = true;
  plane.material.opacity = 0.22;
  plane.rotation.x = Math.PI / 2;
  grid.add(plane);
  const axes = [
    [new THREE.Vector3(), new THREE.Vector3(18, 0, 0), 0x4f9bb4],
    [new THREE.Vector3(), new THREE.Vector3(0, 18, 0), 0x477a9e],
    [new THREE.Vector3(), new THREE.Vector3(0, 0, 18), 0x7397c0],
  ];
  axes.forEach(([a, b, color]) => grid.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints([a, b]), new THREE.LineBasicMaterial({ color, transparent: true, opacity: 0.55 }))));
  grid.visible = false;
  scene.add(grid);
}

function addBackground() {
  // Seeded pseudo-random backdrop: stable across runs and screenshots.
  let seed = 0x4d595df4;
  const random = () => ((seed = (Math.imul(seed, 1_664_525) + 1_013_904_223) >>> 0) / 4_294_967_296);
  const count = 2_500;
  const positions = new Float32Array(count * 3);
  for (let i = 0; i < count; i += 1) {
    const theta = random() * Math.PI * 2;
    const z = random() * 2 - 1;
    const radial = Math.sqrt(1 - z * z);
    const radius = 72 + random() * 26;
    positions.set([radius * radial * Math.cos(theta), radius * radial * Math.sin(theta), radius * z], i * 3);
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  scene.add(new THREE.Points(geometry, new THREE.PointsMaterial({ color: 0x7794b0, size: 0.09, transparent: true, opacity: 0.48 })));
}

function initializeRenderer() {
  try {
    renderer = new THREE.WebGLRenderer({ antialias: true, powerPreference: "high-performance" });
  } catch (error) {
    console.error("WebGL renderer initialization failed:", error);
    ui.render_error.classList.remove("hidden");
    return false;
  }
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  renderer.setSize(ui.viewport.clientWidth, ui.viewport.clientHeight);
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.1;
  ui.viewport.prepend(renderer.domElement);

  scene = new THREE.Scene();
  scene.background = new THREE.Color(0x030711);
  scene.fog = new THREE.FogExp2(0x030711, 0.0018);
  camera = new THREE.PerspectiveCamera(49, ui.viewport.clientWidth / ui.viewport.clientHeight, 0.01, 250);
  camera.position.set(18, -30, 24);
  controls = new OrbitControls(camera, renderer.domElement);
  controls.enableDamping = true;
  controls.dampingFactor = 0.055;
  controls.minDistance = 1.2;
  controls.maxDistance = 100;
  scene.add(new THREE.AmbientLight(0x9ab6d1, 0.7), new THREE.PointLight(0x83c6e5, 1.1, 60));
  raycaster = new THREE.Raycaster();
  raycaster.params.Line.threshold = 0.15;

  addBackground();
  addGrid();
  catalog.stars.forEach(addStar);
  addPulsars();
  ship = new THREE.Mesh(
    new THREE.ConeGeometry(0.23, 0.9, 7),
    new THREE.MeshStandardMaterial({ color: 0x7ce6ee, emissive: 0x1a7480, emissiveIntensity: 1.2, metalness: 0.35, roughness: 0.34 }),
  );
  ship.rotation.x = -Math.PI / 2;
  scene.add(ship);
  shipLight = new THREE.PointLight(0x54ddeb, 2, 2.5);
  scene.add(shipLight);
  renderer.domElement.addEventListener("pointerdown", (event) => { pointerDown = [event.clientX, event.clientY]; });
  renderer.domElement.addEventListener("pointerup", onCanvasClick);
  window.addEventListener("resize", resizeRenderer);
  return true;
}

function resizeRenderer() {
  if (!renderer || !camera) return;
  camera.aspect = ui.viewport.clientWidth / ui.viewport.clientHeight;
  camera.updateProjectionMatrix();
  renderer.setSize(ui.viewport.clientWidth, ui.viewport.clientHeight);
}

function onCanvasClick(event) {
  if (!pointerDown || Math.hypot(event.clientX - pointerDown[0], event.clientY - pointerDown[1]) > 5) return;
  pointerDown = null;
  const rect = renderer.domElement.getBoundingClientRect();
  const pointer = new THREE.Vector2(((event.clientX - rect.left) / rect.width) * 2 - 1, -((event.clientY - rect.top) / rect.height) * 2 + 1);
  raycaster.setFromCamera(pointer, camera);
  const hit = raycaster.intersectObjects(starObjects, false)[0];
  if (hit) selectStar(hit.object.userData.star);
}

function format(value, digits = 2) {
  return Number(value).toLocaleString("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits });
}

function selectStar(star) {
  if (!star) return;
  selectedStar = star;
  ui.destination_name.textContent = star.name;
  ui.destination_sub.textContent = star.kind;
  ui.destination_ly.textContent = star.distanceLy.toFixed(2) + " ly";
  ui.destination_pc.textContent = lightYearsToParsecs(star.distanceLy).toFixed(2) + " pc";
  ui.destination_au.textContent = Math.round(lightYearsToAu(star.distanceLy)).toLocaleString("en-US") + " AU";
  ui.destination_select.value = star.id;
  ui.camera_readout.textContent = "TRACKING " + star.name.toUpperCase();
  ui.star_list.querySelectorAll(".object-row").forEach((row) => row.classList.toggle("selected", row.dataset.starId === star.id));
  labels.forEach(({ node, star: item }) => node.classList.toggle("selected", item.id === star.id));
  const p = cartesian(star);
  controls.target.set(p.x, p.y, p.z);
}

function setShipState(text, paused = false) {
  ui.ship_state.innerHTML = "<i></i> " + text;
  ui.ship_state.classList.toggle("paused", paused);
}

function plotCourse() {
  if (!selectedStar) return;
  const p = cartesian(selectedStar);
  const destination = new THREE.Vector3(p.x, p.y, p.z);
  const distance = shipPosition.distanceTo(destination);
  if (distance < 1e-9) {
    flight = null;
    if (routeLine) scene.remove(routeLine);
    ui.flight_progress_label.textContent = "VESSEL AT DESTINATION";
    ui.flight_duration.textContent = "0.00 YR";
    return;
  }
  flight = {
    start: shipPosition.clone(), destination, distance,
    years: transitYears(distance, Number(ui.speed_range.value)), elapsed: 0, progress: 0,
    destinationName: selectedStar.name,
  };
  if (routeLine) scene.remove(routeLine);
  routeLine = new THREE.Line(
    new THREE.BufferGeometry().setFromPoints([shipPosition.clone(), destination]),
    new THREE.LineDashedMaterial({ color: 0x61d8e8, dashSize: 0.28, gapSize: 0.18, transparent: true, opacity: 0.75 }),
  );
  routeLine.computeLineDistances();
  scene.add(routeLine);
  running = false;
  ui.flight_progress_label.textContent = "COURSE PLOTTED · READY";
  ui.flight_duration.textContent = flight.years.toFixed(1) + " YR";
  ui.travel_button.disabled = false;
  ui.travel_button.textContent = "▶ INITIATE BURN";
  ui.pause_button.disabled = true;
  setShipState("COURSE READY");
}

function startFlight() {
  if (!flight) plotCourse();
  if (!flight) return;
  if (flight.progress >= 1) {
    flight.start = shipPosition.clone();
    flight.distance = shipPosition.distanceTo(flight.destination);
    flight.elapsed = 0;
    flight.progress = 0;
    flight.years = transitYears(flight.distance, Number(ui.speed_range.value));
  }
  if (flight.distance < 1e-9) return;
  running = true;
  ui.travel_button.disabled = true;
  ui.pause_button.disabled = false;
  ui.flight_progress_label.textContent = "IN TRANSIT";
  setShipState("UNDERWAY");
}

function pauseFlight() {
  if (!running) return;
  running = false;
  ui.travel_button.disabled = false;
  ui.travel_button.textContent = "▶ RESUME BURN";
  ui.pause_button.disabled = true;
  ui.flight_progress_label.textContent = "FLIGHT PAUSED";
  setShipState("PAUSED", true);
}

function updateFlight(deltaSeconds) {
  if (!running || !flight) return;
  const scale = TIME_SCALES[Number(ui.time_range.value)];
  const simulatedYears = (deltaSeconds * scale) / SECONDS_PER_JULIAN_YEAR;
  const advanced = Math.min(Math.max(0, flight.years - flight.elapsed), simulatedYears);
  flight.elapsed += advanced;
  flight.progress = Math.min(1, flight.elapsed / flight.years);
  const next = flight.start.clone().lerp(flight.destination, flight.progress);
  totalTravelledLy += shipPosition.distanceTo(next);
  shipPosition.copy(next);
  shipClockYears += advanced;
  if (flight.progress >= 1) {
    shipPosition.copy(flight.destination);
    running = false;
    ui.travel_button.disabled = false;
    ui.travel_button.textContent = "✓ ARRIVED";
    ui.pause_button.disabled = true;
    ui.flight_progress_label.textContent = "DESTINATION REACHED";
    setShipState("ARRIVED");
    controls.target.copy(shipPosition);
  }
}

function renderLabel(entry, width, height) {
  const p = entry.object.position.clone().project(camera);
  const visible = p.z > -1 && p.z < 1 && Math.abs(p.x) < 1.15 && Math.abs(p.y) < 1.15;
  entry.node.style.display = visible ? "block" : "none";
  if (visible) {
    entry.node.style.left = ((p.x * 0.5 + 0.5) * width) + "px";
    entry.node.style.top = ((-p.y * 0.5 + 0.5) * height) + "px";
  }
}

function updateInterface() {
  ui.ship_position.innerHTML = format(shipPosition.length(), 3) + " <small>LY</small>";
  ui.ship_velocity.innerHTML = Number(ui.speed_range.value).toFixed(3) + " <small>c</small>";
  ui.ship_travelled.innerHTML = format(totalTravelledLy, 3) + " <small>LY</small>";
  ui.ship_clock.innerHTML = format(shipClockYears, 2) + " <small>YR</small>";
  ui.hud_coordinates.textContent = "VESSEL / " + format(shipPosition.x, 3) + ", " + format(shipPosition.y, 3) + ", " + format(shipPosition.z, 3) + " LY";
  if (flight) {
    ui.flight_progress.style.width = (flight.progress * 100) + "%";
    if (running) ui.flight_progress_label.textContent = (flight.progress * 100).toFixed(1) + "% · " + flight.destinationName.toUpperCase();
  }
}

function animate(now) {
  requestAnimationFrame(animate);
  const delta = Math.min((now - previousFrame) / 1000, 0.1);
  previousFrame = now;
  updateFlight(delta);
  if (ship) {
    ship.position.copy(shipPosition);
    shipLight.position.copy(shipPosition);
    if (flight) {
      const direction = flight.destination.clone().sub(shipPosition);
      if (direction.lengthSq() > 1e-9) ship.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), direction.normalize());
      if (routeLine) {
        routeLine.geometry.dispose();
        routeLine.geometry = new THREE.BufferGeometry().setFromPoints([shipPosition.clone(), flight.destination.clone()]);
        routeLine.computeLineDistances();
      }
    }
  }
  controls.update();
  renderer.render(scene, camera);
  labels.forEach((entry) => renderLabel(entry, ui.viewport.clientWidth, ui.viewport.clientHeight));
  pulsarLabels.forEach((entry) => renderLabel(entry, ui.viewport.clientWidth, ui.viewport.clientHeight));
  updateInterface();
}

async function boot() {
  try {
    const response = await fetch("./data/local-neighbourhood.json", { cache: "no-store" });
    if (!response.ok) throw new Error("Catalogue fixture request failed: HTTP " + response.status);
    catalog = await response.json();
    if (!Array.isArray(catalog.stars) || !Array.isArray(catalog.pulsars)) throw new Error("Catalogue fixture is missing stars or pulsars arrays");
    ui.star_count.textContent = (catalog.stars.length - 1) + " STARS";
    catalog.stars.filter((star) => star.id !== "sol").forEach((star) => {
      const option = document.createElement("option");
      option.value = star.id;
      option.textContent = star.name;
      ui.destination_select.appendChild(option);
      const row = document.createElement("button");
      row.type = "button";
      row.className = "object-row";
      row.dataset.starId = star.id;
      row.innerHTML = "<i class=\"object-point\"></i><span class=\"object-name\"></span><span class=\"object-kind\"></span>";
      row.querySelector(".object-name").textContent = star.name;
      row.querySelector(".object-kind").textContent = star.distanceLy.toFixed(2) + " ly";
      row.addEventListener("click", () => selectStar(star));
      ui.star_list.appendChild(row);
    });
    catalog.pulsars.forEach((pulsar) => {
      const row = document.createElement("div");
      row.className = "pulsar-row";
      const name = document.createElement("span");
      name.textContent = pulsar.name;
      const status = document.createElement("span");
      status.textContent = "BEARING KNOWN";
      row.append(name, status);
      ui.pulsar_list.appendChild(row);
    });
    $("pulsar-lock-count").textContent = catalog.pulsars.length + " / " + catalog.pulsars.length;
    selectedStar = catalog.stars.find((star) => star.id === "alpha-centauri") || catalog.stars[1];
    ui.speed_value.textContent = Number(ui.speed_range.value).toFixed(3) + " c";
    ui.time_value.textContent = TIME_SCALES[Number(ui.time_range.value)].toLocaleString("en-US") + "×";
    if (!initializeRenderer()) return;
    ui.destination_select.addEventListener("change", () => selectStar(catalog.stars.find((star) => star.id === ui.destination_select.value)));
    ui.set_course.addEventListener("click", plotCourse);
    ui.focus_star.addEventListener("click", () => selectedStar && selectStar(selectedStar));
    ui.travel_button.addEventListener("click", startFlight);
    ui.pause_button.addEventListener("click", pauseFlight);
    ui.speed_range.addEventListener("input", () => {
      ui.speed_value.textContent = Number(ui.speed_range.value).toFixed(3) + " c";
      if (flight && !running && flight.progress === 0) {
        flight.years = transitYears(flight.distance, Number(ui.speed_range.value));
        ui.flight_duration.textContent = flight.years.toFixed(1) + " YR";
      }
    });
    ui.time_range.addEventListener("input", () => { ui.time_value.textContent = TIME_SCALES[Number(ui.time_range.value)].toLocaleString("en-US") + "×"; });
    document.querySelectorAll(".view-tab").forEach((button) => button.addEventListener("click", () => {
      document.querySelectorAll(".view-tab").forEach((tab) => tab.classList.toggle("active", tab === button));
      grid.visible = button.dataset.view === "reference";
    }));
    selectStar(selectedStar);
    requestAnimationFrame(animate);
  } catch (error) {
    console.error("Galactic Navigator startup failed:", error);
    ui.render_error.classList.remove("hidden");
    ui.render_error.querySelector("strong").textContent = "Prototype could not start";
    ui.render_error.querySelector("span").textContent = error.message + ". Serve this directory over HTTP and check the Three.js CDN connection.";
  }
}

boot();