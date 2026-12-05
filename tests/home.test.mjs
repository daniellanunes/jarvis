// Casa tab helpers (src/jarvis/home_util.ts).

import { test } from "node:test";
import assert from "node:assert/strict";
import { canToggle, groups, isOn, stateText } from "../src/jarvis/home_util.ts";

const e = (id, name, area, state, extra = {}) => ({
  id, name, area, state, domain: id.split(".")[0], deviceClass: "", unit: "", brightness: null, targetTemp: null, currentTemp: null, ...extra,
});

test("states read in Portuguese", () => {
  assert.equal(stateText(e("light.a", "A", "", "on", { brightness: 70 })), "Ligada, 70%");
  assert.equal(stateText(e("light.a", "A", "", "off")), "Desligada");
  assert.equal(stateText(e("climate.a", "A", "", "cool", { targetTemp: 23, currentTemp: 26.5 })), "Resfriando, 23°, ambiente 26,5°");
  assert.equal(stateText(e("sensor.t", "T", "", "24.62", { unit: "°C" })), "24,6 °C");
  assert.equal(stateText(e("binary_sensor.p", "P", "", "on", { deviceClass: "door" })), "Aberta");
  assert.equal(stateText(e("binary_sensor.f", "F", "", "on", { deviceClass: "smoke" })), "ALERTA");
  assert.equal(stateText(e("scene.c", "C", "", "unknown")), "Toque para ativar");
  assert.equal(stateText(e("light.x", "X", "", "unavailable")), "Indisponível");
});

test("a tap only for what is safe", () => {
  assert.equal(canToggle(e("light.a", "A", "", "off")), true);
  assert.equal(canToggle(e("cover.c", "C", "", "closed")), true);
  assert.equal(canToggle(e("cover.g", "G", "", "closed", { deviceClass: "garage" })), false);
  assert.equal(canToggle(e("lock.p", "P", "", "locked")), false);
  assert.equal(canToggle(e("sensor.t", "T", "", "20")), false);
  assert.equal(canToggle(e("light.x", "X", "", "unavailable")), false);
  assert.equal(isOn(e("climate.a", "A", "", "cool")), true);
  assert.equal(isOn(e("light.a", "A", "", "off")), false);
});

test("favorites first, then rooms, then useful sensors", () => {
  const list = [
    e("light.q", "Luz", "Quarto", "off"),
    e("light.s", "Teto", "Sala", "on"),
    e("scene.c", "Cinema", "", "unknown"),
    e("sensor.t", "Temperatura", "Sala", "24", { deviceClass: "temperature" }),
    e("sensor.x", "Uptime", "", "3"),
  ];
  const g = groups(list, ["scene.c"]);
  assert.deepEqual(g.map((x) => x.title), ["Favoritos", "Quarto", "Sala", "Sem cômodo", "Sensores"]);
  assert.deepEqual(g.at(-1).items.map((x) => x.id), ["sensor.t"], "only useful sensors");
  assert.deepEqual(groups(list, [], "sála").map((x) => x.title), ["Sala", "Sensores"], "search ignores accents");
});

test("Smart Life plugs show their power, and get their own group", () => {
  // Tuya ids have no "." to take the domain from: Rust sends it ("switch").
  assert.equal(stateText(e("tuya:p1:switch_1", "Tomada", "", "on", { domain: "switch", powerW: 35.2 })), "Ligado · 35,2 W");
  assert.equal(stateText(e("tuya:p1:switch_1", "Tomada", "", "off", { domain: "switch", powerW: 0 })), "Desligado");
  assert.equal(stateText(e("switch.cafe", "Café", "", "on")), "Ligado");
  const g = groups([e("tuya:p1:switch_1", "Tomada", "", "on", { domain: "switch" }), e("light.s", "Teto", "Sala", "on")], []);
  assert.deepEqual(g.map((x) => x.title), ["Sala", "Smart Life"]);
});
