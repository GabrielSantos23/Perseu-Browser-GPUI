import { getCollection, type CollectionEntry } from 'astro:content';

export type Release = CollectionEntry<'changelog'>;

const parts = (version: string) => version.split('.').map((part) => Number.parseInt(part, 10) || 0);

/** Whether `a` is the newer version: 0.10.0 is newer than 0.9.2. */
function newer(a: string, b: string): number {
  const [left, right] = [parts(a), parts(b)];
  for (let at = 0; at < Math.max(left.length, right.length); at++) {
    const difference = (right[at] ?? 0) - (left[at] ?? 0);
    if (difference) return difference;
  }
  return 0;
}

/** Every version in the changelog, newest first. */
export async function releases(): Promise<Release[]> {
  const all = await getCollection('changelog');
  return all.sort((a, b) => newer(a.data.version, b.data.version));
}
