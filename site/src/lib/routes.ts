// Where a file of the repository is on the site, and where else on GitHub.
import { posix } from 'node:path';
import { statSync } from 'node:fs';
import { join } from 'node:path';
import { GITHUB, REVISION, ROOT } from './repo.ts';

const routes: [RegExp, (found: RegExpExecArray) => string][] = [
  [/^docs\/architecture\.md$/, () => '/docs/how/architecture/'],
  [/^docs\/adr\/0*(\d+)-.*\.md$/, (m) => `/docs/how/decisions/${m[1]}/`],
  [/^docs\/adr\/?$/, () => '/docs/how/decisions/'],
  [/^docs\/guides\/README\.md$/, () => '/docs/guides/'],
  [/^docs\/guides\/([a-z0-9-]+)\.md$/, (m) => `/docs/guides/${m[1]}/`],
  [/^docs\/state\.md$/, () => '/docs/state/'],
  [/^docs\/canvas\.md$/, () => '/docs/canvas/'],
  [/^extensions\/browser\/skills\/nativane-browser\/using\.md$/, () => '/docs/browser/'],
  [/^docs\/install-cpp\.md$/, () => '/docs/install-cpp/'],
  [/^docs\/extensions\.md$/, () => '/docs/extensions/'],
  [/^docs\/inspection\.schema\.json$/, () => '/docs/inspect/protocol/'],
  [/^skills\/nativane\/SKILL\.md$/, () => '/docs/agents/'],
  [/^skills\/nativane\/reference\/([a-z]+)\.md$/, (m) => `/docs/reference/${m[1]}/`],
  [/^crates\/nativane\/examples\/([a-z_]+)\.rs$/, (m) => `/docs/examples/${m[1]}/`],
  [/^LICENSE$/, () => '/docs/licences/'],
];

/**
 * The address of a link in the file `from`. An anchor alone stays, unless the
 * page shows only a part of the file and `whole` names the page of all of it.
 */
export function resolve(from: string, href: string, whole?: string): string {
  if (/^([a-z]+:|\/)/i.test(href)) return href;
  if (href.startsWith('#')) return whole ? whole + href : href;
  const [path = '', anchor] = href.split('#');
  const target = posix.normalize(posix.join(posix.dirname(from), path)).replace(/\/$/, '');
  const fragment = anchor ? `#${anchor}` : '';
  for (const [pattern, url] of routes) {
    const found = pattern.exec(target);
    if (found) return url(found) + fragment;
  }
  const kind = statSync(join(ROOT, target)).isDirectory() ? 'tree' : 'blob';
  return `${GITHUB}/${kind}/${REVISION}/${target}${fragment}`;
}
