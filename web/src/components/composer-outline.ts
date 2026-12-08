// The composer's outline (DESIGN.md §5.5, owner's mockup of 2026-12-08): one path for the bar
// and, once the message spans two lines, the bubble its toolbar moves into, rising from the bar's
// top edge near its end with a rounded top and two hollow shoulders. The fill, the lip and the
// focus ring all follow it. The desktop draws the same outline in `composer/bubble.rs`.

/** The bubble at its full size, in the bar's box (x from the bar's start, y down from its top edge). */
export interface BubbleSize {
  /** Where the bubble ends, from the bar's start. */
  end: number;
  width: number;
  /** How far its top stands above the bar's top edge. */
  rise: number;
  /** The hollow shoulders' radius. */
  fillet: number;
  /** Its top corners' radius at most: half the bubble's own height. */
  topRadius: number;
  /** Its width as it starts to grow, as a share of `width`. */
  startShare: number;
}

/** The bubble's edges at `progress` of its spring (0 gone, 1 grown; a bounce passes 1). */
export interface BubbleShape {
  start: number;
  end: number;
  rise: number;
  fillet: number;
  topRadius: number;
}

const SHOWN_RISE = 0.5;

/** The bubble at `progress`, or null while it is too low to draw. */
export function bubbleAtProgress(size: BubbleSize, progress: number): BubbleShape | null {
  const rise = size.rise * Math.max(progress, 0);
  if (rise < SHOWN_RISE) {
    return null;
  }
  const grown = Math.min(Math.max(progress, 0), 1);
  const start = size.end - size.width * (size.startShare + (1 - size.startShare) * grown);
  // Never taller than the rise allows: the shoulders and the top's corners share it.
  const fillet = Math.min(size.fillet * grown, rise / 2);
  const topRadius = Math.max(0, Math.min(size.topRadius, (size.end - start) / 2, rise - fillet));
  return { start, end: size.end, rise, fillet, topRadius };
}

/** The bar's corner radius at `progress`: calmer as the bubble grows. */
export function barRadiusAtProgress(radius: number, multilineRadius: number, progress: number): number {
  const grown = Math.min(Math.max(progress, 0), 1);
  return radius + (multilineRadius - radius) * grown;
}

const round = (value: number) => Math.round(value * 100) / 100;

/** The outline of a bar `width` × `height` with corners of `radius`, and the bubble when there is one. */
export function composerOutlinePath(width: number, height: number, radius: number, bubble: BubbleShape | null): string {
  const r = round(Math.max(0, Math.min(radius, height / 2, width / 2)));
  const w = round(width);
  const h = round(height);
  const parts = [`M${r} 0`];
  if (bubble) {
    const { fillet: f, topRadius: t } = bubble;
    const start = round(bubble.start);
    const end = round(bubble.end);
    const top = round(-bubble.rise);
    const fr = round(f);
    const tr = round(t);
    parts.push(
      `L${round(start - f)} 0`,
      `A${fr} ${fr} 0 0 0 ${start} ${round(-f)}`,
      `L${start} ${round(-bubble.rise + t)}`,
      `A${tr} ${tr} 0 0 1 ${round(start + t)} ${top}`,
      `L${round(end - t)} ${top}`,
      `A${tr} ${tr} 0 0 1 ${end} ${round(-bubble.rise + t)}`,
      `L${end} ${round(-f)}`,
      `A${fr} ${fr} 0 0 0 ${round(end + f)} 0`,
    );
  }
  parts.push(
    `L${round(w - r)} 0`,
    `A${r} ${r} 0 0 1 ${w} ${r}`,
    `L${w} ${round(h - r)}`,
    `A${r} ${r} 0 0 1 ${round(w - r)} ${h}`,
    `L${r} ${h}`,
    `A${r} ${r} 0 0 1 0 ${round(h - r)}`,
    `L0 ${r}`,
    `A${r} ${r} 0 0 1 ${r} 0`,
    "Z",
  );
  return parts.join(" ");
}

/** One step of a damped spring towards `target`, as the desktop's `gpui_base::motion::spring`. */
export function springStep(
  position: number,
  velocity: number,
  target: number,
  responseSeconds: number,
  damping: number,
  elapsedSeconds: number,
): { position: number; velocity: number } {
  const frequency = (2 * Math.PI) / responseSeconds;
  const stiffness = frequency * frequency;
  const friction = 2 * damping * frequency;
  // Small fixed substeps keep a slow frame from blowing the spring up.
  const steps = Math.max(1, Math.ceil(elapsedSeconds / (1 / 240)));
  const step = elapsedSeconds / steps;
  let p = position;
  let v = velocity;
  for (let index = 0; index < steps; index += 1) {
    v += (stiffness * (target - p) - friction * v) * step;
    p += v * step;
  }
  return { position: p, velocity: v };
}

/** Whether one line of `textWidth` fits a field whose text box is `singleLineWidth` wide. */
export function fitsOnOneLine(text: string, textWidth: number, singleLineWidth: number): boolean {
  return !text.includes("\n") && textWidth <= singleLineWidth;
}
