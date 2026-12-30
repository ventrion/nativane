import type { APIRoute } from 'astro';
import languages from '../data/languages.json';

export const GET: APIRoute = ({ site }) => {
  const at = (path: string) => new URL(path, site).href;
  return new Response(
    `# Nativane

> A code-first toolkit for native user interfaces, written in Rust, C++, Python or Go.

To write or repair an application, read the skill and the reference of your language.
They are plain Markdown and always those of the published revision.

- [The skill](${at('/skill/SKILL.md')})
${languages.map((l) => `- [Reference for ${l.name}](${at(`/skill/reference/${l.id}.md`)})`).join('\n')}
- [All of the skill as one archive](${at('/skill.zip')})
`,
    { headers: { 'content-type': 'text/plain; charset=utf-8' } },
  );
};
