// Where Perseus puts the extensions that are not pinned: bubbles packed as the
// cells of a honeycomb, round the end of the address pill. This is `places`
// in app/src/browser/extensions/cluster.rs, by hand, so that the drawing of
// it on the front page is laid out as the browser lays it out. If the comb
// changes there, it changes here.

export const SIZE = 36;
const GAP = 6;
const PITCH = SIZE + GAP;
const PILL_END = 17;
const SIDEBAR_END = 21;
const PILL_HALF = 17;
const PILL_CORNER = 10;
const SNAP = 0.75;
const TOP = -45;

// The gap between the pill, with its round corners, and a bubble here.
const gapToPill = (x: number, y: number) => {
  const across = Math.max(x - (PILL_END - PILL_CORNER), 0);
  const down = Math.max(Math.abs(y) - (PILL_HALF - PILL_CORNER), 0);
  return Math.hypot(across, down) - PILL_CORNER - SIZE / 2;
};

// Whether a bubble may be here: clear of the pill and of the buttons above
// it, and no further left than `reach`.
const fits = (x: number, y: number, reach: number) => {
  if (x < -reach || y < TOP) return false;
  const across = Math.max(x - SIDEBAR_END, 0);
  const down = Math.max(y + PILL_HALF, 0);
  return Math.hypot(across, down) - SIZE / 2 >= GAP - SNAP && gapToPill(x, y) >= GAP - SNAP;
};

/** The bubbles' middles, from the middle of the pill's last button: first
 *  the way to the list of them all, then each extension's, nearest first. */
export function places(extensions: number, reach: number): [number, number][] {
  const rows = PITCH * 0.8660254;
  const under = PILL_HALF + GAP + SIZE / 2;
  const past = PILL_END + GAP + SIZE / 2;
  const place = (row: number, across: number): [number, number] => [past + (row / 2 + across) * PITCH, under + (row - 1) * rows];
  const middle = [1, -1];
  const list = [1, -2];
  const listAt = place(list[0], list[1]).map(Math.round) as [number, number];
  const found: { rank: [number, number, number]; at: [number, number] }[] = [];
  for (let row = -2; row <= 6; row++) {
    for (let across = -10; across <= 10; across++) {
      const [x, y] = place(row, across);
      if ((row === list[0] && across === list[1]) || !fits(x, y, reach)) continue;
      const [down, over] = [row - middle[0], across - middle[1]];
      const ring = Math.max(Math.abs(down), Math.abs(over), Math.abs(down + over));
      const round = y < 0 || (x < listAt[0] && y < listAt[1] + 1);
      found.push({ rank: [ring, round ? 1 : 0, Math.round(Math.hypot(x, y) * 2)], at: [Math.round(x), Math.round(y)] });
    }
  }
  found.sort((a, b) => a.rank[0] - b.rank[0] || a.rank[1] - b.rank[1] || a.rank[2] - b.rank[2]);
  return [listAt, ...found.slice(0, extensions).map((each) => each.at)];
}
