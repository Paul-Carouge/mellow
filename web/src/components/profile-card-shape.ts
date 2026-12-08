// The profile card's bump (DESIGN.md §5.7), in any unit (the web draws it in rem): a disc rising above the card's top edge, joined to it
// by two hollow fillets tangent to both, drawn as one outline so no seam or corner shows at the
// joins. The desktop draws the same outline in `components/profile_card.rs`.

/** How far the outline runs into the card below its edge, as a share of the rise, so the fills overlap. */
const OVERLAP_SHARE_OF_RISE = 0.05;

export interface ProfileBump {
  /** The outline, in a box `width` wide and `height` tall whose top is the bump's top. */
  path: string;
  width: number;
  height: number;
  /** From the box's start to the disc's centre. */
  centreX: number;
}

/** The bump of a disc of `radius` rising `rise` above the card edge, with fillets of `filletRadius`. */
export function profileBump(radius: number, rise: number, filletRadius: number): ProfileBump {
  if (!(radius > 0 && filletRadius > 0 && rise > 0 && rise < 2 * radius)) {
    throw new RangeError("a bump needs a positive radius and fillet and a rise under its diameter");
  }
  // The fillet's centre sits one fillet radius above the edge, touching the disc from outside.
  const centreToFilletY = radius - (rise - filletRadius);
  const centreDistance = radius + filletRadius;
  const centreToFilletX = Math.sqrt(centreDistance ** 2 - centreToFilletY ** 2);
  const tangentX = centreToFilletX - (radius * centreToFilletX) / centreDistance;
  const tangentY = radius - (radius * centreToFilletY) / centreDistance;
  const width = 2 * centreToFilletX;
  const isLargeArc = centreToFilletY < 0 ? 1 : 0;
  const round = (value: number) => Math.round(value * 10_000) / 10_000;
  const path = [
    `M0 ${round(rise * (1 + OVERLAP_SHARE_OF_RISE))}`,
    `V${round(rise)}`,
    `A${filletRadius} ${filletRadius} 0 0 0 ${round(tangentX)} ${round(tangentY)}`,
    `A${radius} ${radius} 0 ${isLargeArc} 1 ${round(width - tangentX)} ${round(tangentY)}`,
    `A${filletRadius} ${filletRadius} 0 0 0 ${round(width)} ${round(rise)}`,
    `V${round(rise * (1 + OVERLAP_SHARE_OF_RISE))}`,
    "Z",
  ].join(" ");
  return { path, width, height: rise * (1 + OVERLAP_SHARE_OF_RISE), centreX: centreToFilletX };
}

/** The foot's wave, in a 300 × 56 box stretched to the card: two soft crests. */
export const PROFILE_WAVE_PATH = "M0 20 C 40 8, 80 8, 120 17 S 200 28, 240 17 S 290 8, 300 12 V56 H0 Z";
export const PROFILE_WAVE_VIEW_BOX = "0 0 300 56";
