// The numbers in "How it performs" on the front page.
//
// They are measured: scripts/bench.py made them, and what it wrote is in
// docs/benchmarks/, one file per run, with how it was done in the README
// there. The ones here are those runs' medians. (Ten sites, for Perseus,
// Chrome, Brave and Zen, is the ten-tab median less the median at rest:
// 1958 - 464, 2143 - 480, 1952 - 222 and 2856 - 858.) Change them only to what a new run gives, and
// say so in that README. While `MEASURED` is false the page says the numbers
// are samples.
export const MEASURED = true;

// What the numbers are, so none says more than it measured. Not on the page
// now: it was taken off for the look of it. `Benchmarks.astro` can show it
// again in a paragraph under the cards.
// Launch is timed the same way for every browser, to its first window of its
// own on the screen, and Perseus's window is up before its browser is drawn in
// it (docs/benchmarks/README.md, "Perseus's launch").
export const NOTE =
  "Launch is timed the same way for every browser: from the app's process starting to its first window on the " +
  "screen. Perseus's window is up, in its space's color, at 0.21 s, and the browser is drawn in it at about 0.32 s. " +
  'Warm starts, medians, on one MacBook Pro (M3 Pro, macOS 26.6), 24–25 November 2026. Arc and Dia need an ' +
  'account and Safari has only one profile, so those three ran on one in daily use; the others on new, empty ones.';

export interface Benchmark {
  /** Which of the page's translations names and explains it. */
  key: 'launch' | 'rest' | 'ten';
  name: string;
  /** What was timed or weighed, in a few words. */
  what: string;
  unit: string;
  /** Every one of these is better when it is lower. They are in order, best
   *  first, and Perseus is where it stands. */
  results: { browser: string; value: number }[];
}

export const BENCHMARKS: Benchmark[] = [
  {
    key: 'launch',
    name: 'Launch',
    what: 'From starting the app to its window being on screen.',
    unit: 's',
    results: [
      { browser: 'Perseus', value: 0.21 },
      { browser: 'Chrome', value: 0.43 },
      { browser: 'Brave', value: 0.43 },
      { browser: 'Safari', value: 0.84 },
      { browser: 'Zen', value: 0.98 },
      { browser: 'Dia', value: 1.26 },
      { browser: 'Arc', value: 2.55 },
    ],
  },
  {
    key: 'rest',
    name: 'Memory at rest',
    what: 'The whole browser with one small page open, left alone.',
    unit: 'MB',
    results: [
      { browser: 'Brave', value: 222 },
      { browser: 'Safari', value: 285 },
      { browser: 'Perseus', value: 464 },
      { browser: 'Dia', value: 478 },
      { browser: 'Chrome', value: 480 },
      { browser: 'Zen', value: 858 },
      { browser: 'Arc', value: 933 },
    ],
  },
  {
    key: 'ten',
    name: 'Ten sites',
    what: 'What the same ten sites add once they are open and settled.',
    unit: 'MB',
    results: [
      { browser: 'Safari', value: 1104 },
      { browser: 'Perseus', value: 1494 },
      { browser: 'Chrome', value: 1663 },
      { browser: 'Brave', value: 1730 },
      { browser: 'Zen', value: 1998 },
      { browser: 'Dia', value: 2082 },
      { browser: 'Arc', value: 2188 },
    ],
  },
];
