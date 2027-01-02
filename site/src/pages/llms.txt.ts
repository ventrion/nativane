import type { APIRoute } from 'astro';
import languages from '../data/languages.json';
import { all, guides as allGuides } from '../lib/data.ts';
import { sections } from '../lib/repo.ts';

// Links of the document lead to files of the repository: only their text stays.
const plain = (text: string) => text.replace(/\[([^\]]+)\]\([^)]+\)/g, '$1');

export const GET: APIRoute = async ({ site }) => {
  const at = (path: string) => new URL(path, site).href;
  const [state] = await all('state');
  const guides = await allGuides();
  const parts = sections(state.body);
  const part = (heading: string) => plain(parts.find((p) => p.heading === heading)!.text);
  return new Response(
    `# Nativane

> A native UI toolkit for desktop apps in Rust, C++, Python, Go, TypeScript and C# (experimental). It uses GTK 4 on Linux,
> Win32 on Windows and AppKit on macOS. A running app can be inspected, operated and
> checked from the command line or through MCP.

To write or repair an application, read the skill and the reference of your language.
They are plain Markdown and always those of the published revision.
\`nativane skill install\` puts the skill into a project, \`nativane mcp\` is the MCP server.

## For writing an app

- [The skill](${at('/skill/SKILL.md')})
${languages.map((l) => `- [Reference for ${l.name}](${at(`/skill/reference/${l.id}.md`)})`).join('\n')}
- [All of the skill as one archive](${at('/skill.zip')})
${languages.map((l) => `- [Install and start with ${l.name}](${at(`/docs/start/${l.id}/`)})`).join('\n')}

- [All ways to install Nativane for C++, and how an application ships](${at('/docs/install-cpp/')})

## Guides

${guides.map((g) => `- [${g.title}](${at(`/docs/guides/${g.file.split('/').at(-1).replace('.md', '')}/`)})`).join('\n')}

## Beyond the controls

- [The canvas: charts and drawings with parts to choose](${at('/docs/canvas/')})
- [The browser view, experimental: web pages in an application](${at('/docs/browser/')})
- [Put Nativane into an application that you have](${at('/docs/guides/embedding/')})
- [Write an extension: a widget of your own for Rust, C++, Python, Go, TypeScript and C#](${at('/docs/extensions/')})

## For choosing a toolkit

- [What it can do, as JSON](${at('/capabilities.json')})
- [Every kind of control](${at('/docs/controls/')})
- [Measurements](${at('/docs/measurements/')})

### What works

${part('Works')}

### What is not there

${part('Not there')}
`,
    { headers: { 'content-type': 'text/plain; charset=utf-8' } },
  );
};
