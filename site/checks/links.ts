// Right: every link and anchor inside the site leads somewhere, and every link
// to a file of the repository to one of the revision that is built.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { GITHUB, REVISION, ROOT } from '../src/lib/repo.ts';
import { fileOf, has, html, pages, report } from './pages.ts';

const findings: string[] = [];
const ids = new Map<string, Set<string>>();
const idsOf = (url: string) => {
  let found = ids.get(url);
  if (!found) ids.set(url, (found = new Set([...html(url).matchAll(/\sid="([^"]*)"/g)].map((m) => m[1]!))));
  return found;
};
const inRepository = new Map<string, boolean>();
function isThere(path: string): boolean {
  let found = inRepository.get(path);
  if (found === undefined) {
    try {
      execFileSync('git', ['-C', ROOT, 'cat-file', '-e', `${REVISION}:${path}`], { stdio: 'ignore' });
      found = true;
    } catch {
      found = false;
    }
    inRepository.set(path, found);
  }
  return found;
}

function follow(from: string, link: string) {
  const address = link.replaceAll('&amp;', '&').replaceAll('&#38;', '&');
  const [, kind, path] = new RegExp(`^${GITHUB}/(blob|tree)/${REVISION}/([^#?]*)`).exec(address) ?? [];
  if (kind) {
    if (!isThere(path!)) findings.push(`${from}: ${path} is not in revision ${REVISION.slice(0, 8)}`);
    return;
  }
  const url = new URL(address.replace('https://nativane.dev', ''), `http://site${from}`);
  if (url.host !== 'site') return;
  if (!has(url.pathname)) {
    findings.push(`${from}: the link ${link} leads nowhere`);
  } else if (url.hash && url.pathname.endsWith('/') && !idsOf(url.pathname).has(decodeURIComponent(url.hash.slice(1)))) {
    findings.push(`${from}: no anchor for ${link}`);
  }
}

for (const page of pages()) {
  // Only what is in a tag: in the text, `<` is written as an entity.
  for (const [tag] of html(page).matchAll(/<[a-zA-Z][^>]*>/g)) {
    for (const [, name, value] of tag.matchAll(/\s(href|src|srcset)="([^"]*)"/g)) {
      // Each file of a set is followed by its width.
      const links = name === 'srcset' ? value!.split(',').map((one) => one.trim().split(' ')[0]!) : [value!];
      for (const link of links) follow(page, link);
    }
  }
}
for (const file of ['/llms.txt', '/sitemap.xml']) {
  for (const [link] of readFileSync(fileOf(file), 'utf8').matchAll(/https:\/\/nativane\.dev[^\s)<]*/g)) {
    follow('/', link);
  }
}
report('right', findings);
