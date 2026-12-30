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

/** Whether an application was recorded, light and dark. */
export const recording = (platform: string, program: string): boolean =>
  ['light', 'dark'].every((scheme) =>
    existsSync(join(SHOWCASE, `${platform}/${scheme}/${program}.mp4`)),
  );
