import { defineCollection, defineMarkoPressConfig, glob } from 'markopress';
import { z } from 'zod';

export default defineMarkoPressConfig({
  lang: 'en',
  base: process.env.PAGES_BASE || '/',
  theme: { name: 'docs', options: { site: 'Starko', style: 'starlight' } },
  collections: {
    docs: defineCollection({
      loader: glob({ pattern: '**/*.md', base: './content' }),
      schema: z.object({ title: z.string(), description: z.string(), order: z.number() }),
    }),
  },
});
