// What may go into the log (openjarvis.log): personal text — what was said,
// answers, names — only with "Detalhes no log" on (Ajustes → IA & Voz);
// otherwise just its size.

import { State } from "./state";

/** `text` for the log: itself with "Detalhes no log", else "[N caracteres]". */
export function forLog(text: string, enabled = State.settings.jarvisLogContent ?? false): string {
  return enabled ? text : `[${[...text].length} caracteres]`;
}
