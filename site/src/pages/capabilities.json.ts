// What Nativane can do, for programs that choose a toolkit. It comes from the
// API spec, as the pages do.
import type { APIRoute } from 'astro';
import languages from '../data/languages.json';
import packages from '../data/packages.json';
import platforms from '../data/platforms.json';
import { api } from '../lib/data.ts';
import { GITHUB, REVISION } from '../lib/repo.ts';

export const GET: APIRoute = async ({ site }) => {
  const data = await api();
  const at = (path: string) => new URL(path, site).href;
  const capabilities = {
    name: 'Nativane',
    kind: 'native UI toolkit',
    repository: GITHUB,
    revision: REVISION,
    license: 'Apache-2.0',
    status: 'pre-release, the API still changes',
    distribution: packages.some((entry) => entry.published) ? 'packages and source' : 'source',
    // Without `published`, a package of this name is not from this project.
    packages: packages.map(({ language, registry, name, published }) => ({ language, registry, name, published })),
    platforms: platforms.map(({ id, name, system }) => ({
      backend: id,
      name,
      system: system || 'browser',
      languages: id === 'web' ? ['rust'] : languages.map((language) => language.id),
    })),
    kinds: data.kinds.map((kind: any) => ({ name: kind.name, about: kind.doc })),
    inspection: {
      commands: data.commands.map((command: any) => ({ name: command.name, about: command.about })),
      issues: data.issues.map((issue: any) => ({ type: issue.type, about: issue.doc })),
      mcp: 'nativane mcp',
      protocol: at('/inspection.schema.json'),
    },
    skill: { install: 'nativane skill install', archive: at('/skill.zip') },
    limits: at('/docs/state/'),
    documentation: at('/llms.txt'),
  };
  return new Response(`${JSON.stringify(capabilities, null, 2)}\n`, {
    headers: { 'content-type': 'application/json; charset=utf-8' },
  });
};
