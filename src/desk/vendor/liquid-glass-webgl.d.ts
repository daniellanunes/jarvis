export interface GlassParams { radius: number; bevel: number; dist: number; fold: number; bend: number; blur: number; tint: number; disp: number; rim: number; envProj: number }
/** Centre and size in device pixels, from the canvas's bottom left. */
export type GlassRect = { x: number; y: number; w: number; h: number } & Partial<GlassParams>;
export interface LiquidGlass {
  readonly params: GlassParams;
  readonly rects: GlassRect[];
  render(now?: number, width?: number, height?: number): void;
  dispose(): void;
}
export function createLiquidGlass(canvas: HTMLCanvasElement, opts?: { background?: string; transparent?: boolean; nested?: boolean }): LiquidGlass;
