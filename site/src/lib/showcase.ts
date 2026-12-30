// The pictures of the applications in site/showcase, made by its publish.py.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { ROOT } from './repo.ts';

export const SHOWCASE =
  process.env.NATIVANE_SITE_SHOWCASE ?? join(ROOT, 'target/site-showcase/web');

export type Picture = {
  program: string;
  scene: string;
  platform: string;
  scheme: 'light' | 'dark';
  alt: string;
  file: string;
  width: number;
  height: number;
  pixels: number;
  /** The width of the smaller file. */
  small: number;
};

const list = join(SHOWCASE, 'showcase.json');
export const pictures: Picture[] = existsSync(list) ? JSON.parse(readFileSync(list, 'utf8')) : [];

export const picture = (platform: string, program: string, scene: string, scheme = 'light') =>
  pictures.find(
    (p) =>
      p.platform === platform && p.program === program && p.scene === scene && p.scheme === scheme,
  );

/** The commands that a recording shows, and when each was sent, if there is one. */
export function recording(platform: string, scheme: string, program: string) {
  const file = join(SHOWCASE, `${platform}/${scheme}/${program}`);
  if (!existsSync(`${file}.mp4`) || !existsSync(`${file}.json`)) return null;
  const steps: { command: string[]; ms: number }[] = JSON.parse(readFileSync(`${file}.json`, 'utf8'));
  return { url: `/showcase/${platform}/${scheme}/${program}.mp4`, steps };
}
