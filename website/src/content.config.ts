import { defineCollection } from 'astro:content';
import { glob } from 'astro/loaders';
import { z } from 'astro/zod';

// One Markdown file per version in src/content/changelog.
const changelog = defineCollection({
  loader: glob({ pattern: '*.md', base: './src/content/changelog' }),
  schema: z.object({
    version: z.string(),
    title: z.string(),
    // Left out until the version is released.
    date: z.coerce.date().optional(),
  }),
});

export const collections = { changelog };
