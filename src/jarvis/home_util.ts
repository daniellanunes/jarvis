// Pure helpers for the Casa tab (Home Assistant): no DOM, tested in Node.

import type { HaEntity } from "../core/bridge";

/** Devices a tap turns on/off (or runs). Locks, alarms and garages: voice only. */
export function canToggle(e: Pick<HaEntity, "domain" | "deviceClass" | "state">): boolean {
  if (e.state === "unavailable") return false;
  if (e.domain === "cover") return !["garage", "gate", "door"].includes(e.deviceClass);
  return ["light", "switch", "fan", "climate", "media_player", "scene", "script", "vacuum", "input_boolean", "humidifier", "water_heater", "button", "valve"].includes(e.domain);
}

/** Is it on/open/playing (the tile lights up)? */
export function isOn(e: Pick<HaEntity, "state">): boolean {
  return ["on", "open", "opening", "playing", "cleaning", "heat", "cool", "heat_cool", "auto", "dry", "fan_only", "unlocked"].includes(e.state);
}

const fmt = (n: number) => String(Math.round(n * 10) / 10).replace(".", ",");

/** "Ligada, 70%", "Resfriando, 23°", "Aberta", "24,5 °C". */
export function stateText(e: HaEntity): string {
  const s = e.state;
  if (s === "unavailable") return "Indisponível";
  if (s === "unknown") return e.domain === "scene" || e.domain === "script" || e.domain === "button" ? "Toque para ativar" : "Sem informação";
  switch (e.domain) {
    case "light":
      return s === "on" ? (e.brightness != null ? `Ligada, ${e.brightness}%` : "Ligada") : "Desligada";
    case "switch":
      return s === "on" ? (e.powerW != null ? `Ligado · ${fmt(e.powerW)} W` : "Ligado") : "Desligado";
    case "fan":
    case "input_boolean":
    case "humidifier":
      return s === "on" ? "Ligado" : "Desligado";
    case "climate": {
      const mode: Record<string, string> = { off: "Desligado", cool: "Resfriando", heat: "Aquecendo", heat_cool: "Automático", auto: "Automático", dry: "Seco", fan_only: "Ventilando" };
      const parts = [mode[s] ?? s];
      if (s !== "off" && e.targetTemp != null) parts.push(`${fmt(e.targetTemp)}°`);
      if (e.currentTemp != null) parts.push(`ambiente ${fmt(e.currentTemp)}°`);
      return parts.join(", ");
    }
    case "cover":
      return ({ open: "Aberta", closed: "Fechada", opening: "Abrindo", closing: "Fechando" } as Record<string, string>)[s] ?? s;
    case "lock":
      return ({ locked: "Trancada", unlocked: "Destrancada", jammed: "Travada" } as Record<string, string>)[s] ?? s;
    case "media_player":
      return ({ playing: "Tocando", paused: "Pausado", off: "Desligado", standby: "Desligado", idle: "Ligado", on: "Ligado" } as Record<string, string>)[s] ?? s;
    case "binary_sensor": {
      const opening = ["door", "window", "garage_door", "opening"].includes(e.deviceClass);
      if (opening) return s === "on" ? "Aberta" : "Fechada";
      if (["motion", "occupancy", "presence"].includes(e.deviceClass)) return s === "on" ? "Movimento" : "Sem movimento";
      if (["smoke", "gas", "moisture", "carbon_monoxide"].includes(e.deviceClass)) return s === "on" ? "ALERTA" : "Normal";
      return s === "on" ? "Ativo" : "Normal";
    }
    case "sensor": {
      const n = Number(s);
      return Number.isFinite(n) ? `${fmt(n)}${e.unit ? ` ${e.unit}` : ""}` : s;
    }
    case "alarm_control_panel":
      return ({ disarmed: "Desarmado", armed_home: "Armado (em casa)", armed_away: "Armado (fora)", armed_night: "Armado (noite)", triggered: "DISPARADO", arming: "Armando", pending: "Aguardando" } as Record<string, string>)[s] ?? s;
    case "vacuum":
      return ({ cleaning: "Limpando", docked: "Na base", returning: "Voltando", idle: "Parado", paused: "Pausado", error: "Com erro" } as Record<string, string>)[s] ?? s;
    default:
      return s;
  }
}

export interface HomeGroup {
  title: string;
  items: HaEntity[];
}

/**
 * The tab's sections: Favoritos first, then one per area ("Sem cômodo" last),
 * then Sensores. `query` filters by name, area or id.
 */
export function groups(list: HaEntity[], favorites: string[], query = ""): HomeGroup[] {
  const q = query.trim().toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");
  const norm = (s: string) => s.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");
  const match = (e: HaEntity) => !q || norm(`${e.name} ${e.area} ${e.id}`).includes(q);
  const shown = list.filter(match);
  const sensor = (e: HaEntity) => e.domain === "sensor" || e.domain === "binary_sensor";
  const out: HomeGroup[] = [];
  const favs = favorites.map((id) => shown.find((e) => e.id === id)).filter((e): e is HaEntity => !!e);
  if (favs.length) out.push({ title: "Favoritos", items: favs });
  const byArea = new Map<string, HaEntity[]>();
  for (const e of shown.filter((e) => !sensor(e))) {
    // Smart Life devices have no room here: their own group.
    const k = e.area || (e.id.startsWith("tuya:") ? "Smart Life" : "");
    byArea.set(k, [...(byArea.get(k) ?? []), e]);
  }
  const areas = [...byArea.keys()].filter(Boolean).sort((a, b) => a.localeCompare(b, "pt-BR"));
  for (const a of areas) out.push({ title: a, items: byArea.get(a)! });
  if (byArea.has("")) out.push({ title: "Sem cômodo", items: byArea.get("")! });
  // Sensors: only the ones worth a glance (temperature, humidity, doors, alerts).
  const useful = shown.filter(
    (e) =>
      sensor(e) &&
      ["temperature", "humidity", "door", "window", "garage_door", "opening", "smoke", "gas", "moisture", "carbon_monoxide", "power", "energy", "battery"].includes(e.deviceClass),
  );
  if (useful.length) out.push({ title: "Sensores", items: useful });
  return out;
}
