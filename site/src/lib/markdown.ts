// Markdown to HTML at build time, with the code coloured by class names that
// the style sheet fills, and the links to files of the repository rewritten.
import { createMarkdownProcessor } from '@astrojs/markdown-remark';
import { createCssVariablesTheme } from 'shiki';
import languages from '../data/languages.json';
import packages from '../data/packages.json';
import platforms from '../data/platforms.json';
import { isPlanned, unpublished } from './packages.ts';
import { resolve } from './routes.ts';

type Node = {
  type: string;
  tagName?: string;
  value?: string;
  properties?: Record<string, unknown>;
  children?: Node[];
};

function walk(node: Node, visit: (node: Node, parent: Node, index: number) => void) {
  for (let index = 0; index < (node.children?.length ?? 0); index++) {
    const child = node.children![index]!;
    visit(child, node, index);
    walk(child, visit);
  }
}

/** "ADR 0011 and 0012" as "decisions 11 and 12", each with a link. */
function decisions(node: Node, parent: Node, index: number) {
  const pattern = /\bADR(s?)\s(\d{4}(?:(?:,|\sand)\s\d{4})*)/g;
  if (node.type !== 'text') return;
  // The number is a link in the text itself.
  if (parent.tagName !== 'a' && parent.children![index + 1]?.tagName === 'a') {
    node.value = node.value!.replace(/\bADR(s?) $/, 'decision$1 ');
  }
  if (node.value!.search(pattern) < 0) return;
  if (['code', 'pre'].includes(parent.tagName ?? '')) return;
  const isLink = parent.tagName === 'a';
  const text = (value: string): Node => ({ type: 'text', value });
  const parts: Node[] = [];
  let end = 0;
  for (const found of node.value!.matchAll(pattern)) {
    const before = node.value!.slice(0, found.index);
    const isStart = /(^|[.:]\s)$/.test(before) && (before !== '' || index === 0);
    const many = found[1] || /[\s,]/.test(found[2]!) ? 's' : '';
    parts.push(text(`${node.value!.slice(end, found.index)}${isStart ? 'Decision' : 'decision'}${many} `));
    for (const piece of found[2]!.split(/(\d{4})/).filter(Boolean)) {
      const number = Number(piece);
      parts.push(
        number && !isLink
          ? { type: 'element', tagName: 'a', properties: { href: `/docs/how/decisions/${number}/` }, children: [text(String(number))] }
          : text(number ? String(number) : piece),
      );
    }
    end = found.index + found[0].length;
  }
  parent.children!.splice(index, 1, ...parts, text(node.value!.slice(end)));
}

const textOf = (node: Node): string => node.value ?? (node.children ?? []).map(textOf).join('');

/** The command for a package that is not published yet is a mark, as on the page "Start". */
function planned(node: Node, parent: Node) {
  const isOne = node.tagName === 'code' && parent.tagName !== 'pre' && isPlanned(textOf(node), packages);
  // A block with one goes as a whole: what stands around it is of no use alone.
  const isBlock = node.tagName === 'pre' && unpublished(textOf(node), packages).length > 0;
  if (!isOne && !isBlock) return;
  node.tagName = isBlock ? 'p' : 'span';
  node.properties = { className: ['planned'] };
  node.children = [{ type: 'text', value: 'Not published yet' }];
}

function rewrite() {
  return (tree: Node, file: { data: { astro?: { frontmatter?: Record<string, string> } } }) => {
    const { from, whole } = file.data.astro?.frontmatter ?? {};
    const tables: [Node, number][] = [];
    walk(tree, decisions);
    walk(tree, planned);
    walk(tree, (node, parent, index) => {
      if (from && node.tagName === 'a' && typeof node.properties?.href === 'string') {
        node.properties.href = resolve(from, node.properties.href, whole);
      }
      if (node.tagName === 'table') tables.push([parent, index]);
    });
    // A wide table scrolls by itself, also with the keyboard.
    for (const [parent, index] of tables) {
      parent.children![index] = {
        type: 'element',
        tagName: 'div',
        properties: { className: ['table'], tabIndex: 0, role: 'region', ariaLabel: 'Table' },
        children: [parent.children![index]!],
      };
    }
  };
}

const processor = createMarkdownProcessor({
  syntaxHighlight: 'shiki',
  shikiConfig: {
    theme: createCssVariablesTheme({ name: 'site', variablePrefix: '--code-' }),
  },
  rehypePlugins: [rewrite],
});

export type Heading = { depth: number; slug: string; text: string };
export type Options = { from?: string; whole?: string; shift?: number };

export async function markdown(
  text: string,
  { from, whole, shift = 0 }: Options = {},
): Promise<{ html: string; headings: Heading[] }> {
  const shifted = shift ? shiftHeadings(text, shift) : text;
  const result = await (await processor).render(shifted, {
    frontmatter: { ...(from && { from }), ...(whole && { whole }) },
  });
  return { html: result.code, headings: result.metadata.headings };
}

/** A few words of Markdown, without the paragraph around them. */
export async function inline(text: string, options?: Options): Promise<string> {
  const { html } = await markdown(text, options);
  return html.replace(/^<p>([\s\S]*)<\/p>\s*$/, '$1');
}

export const code = async (text: string, fence: string): Promise<string> => {
  const marks = text.includes('```') ? '````' : '```';
  return (await markdown(`${marks}${fence}\n${text.replace(/\n$/, '')}\n${marks}`)).html;
};

function shiftHeadings(text: string, shift: number): string {
  let fence = false;
  return text
    .split('\n')
    .map((line) => {
      if (line.startsWith('```')) fence = !fence;
      if (fence) return line;
      return line.replace(/^(#+) /, (_, marks: string) => `${'#'.repeat(marks.length + shift)} `);
    })
    .join('\n');
}

/** The languages that a label over a block of code names, such as "C++ and Go". */
function named(label: string): string[] {
  // In a browser, the program in Rust takes its control from JavaScript.
  if (label === 'JavaScript') return ['rust'];
  return label.split(' and ').map((name) => {
    const language = languages.find((l) => l.name === name);
    if (!language) throw new Error(`no language is named ${name}`);
    return language.id;
  });
}

const list = (names: string[]) => names.join(', ').replace(/, ([^,]*)$/, ' and $1');

/**
 * A paragraph that holds for some languages only, with the mark `for: cpp go`
 * at its end. An item of a list stays: it is read next to the others.
 */
export function forLanguages(text: string): string {
  return text.replace(/^(?![-*] )(.+?) <!-- for: ([a-z ]+) -->$/gm, (_, line: string, ids: string) => {
    const names = list(ids.split(' ').map((id) => {
      const language = languages.find((l) => l.id === id);
      if (!language) throw new Error(`no language has the id ${id}`);
      return language.name;
    }));
    const label = line.startsWith(names) ? '' : `<span class="label">${names}: </span>`;
    return `<div class="in-language" data-lang="${ids}">\n\n${label}${line}\n\n</div>`;
  });
}

/** Blocks with the name of their languages above, and the languages found. */
function blocks(text: string): { html: string; found: string[] } {
  const parts = text.split(/^\*\*(.+?)\*\*$/m);
  const found: string[] = [];
  let html = '';
  for (let at = 1; at < parts.length; at += 2) {
    const ids = named(parts[at]!);
    found.push(...ids);
    html += `<div class="in-language" data-lang="${ids.join(' ')}">\n\n**${parts[at]}**\n\n${parts[at + 1]!.trim()}\n\n</div>\n\n`;
  }
  return { html, found };
}

/** For who has chosen a language that is not among those found: what `says` says, and which there are. */
function missing(found: string[], says: (name: string) => string): string {
  const there = [...new Set(found)].map((id) => languages.find((l) => l.id === id)!.name);
  return languages
    .filter((l) => !found.includes(l.id))
    .map((l) => `<p class="in-language not-here" data-lang="${l.id}">${says(l.name)}. It has some in ${list(there)}.</p>\n\n`)
    .join('');
}

/**
 * The code of a guide, which stands for the languages one after the other
 * between two comments, as blocks that the choice of the language shows.
 */
export function byLanguage(text: string): string {
  return text.replace(
    /<!-- code: [^>]*-->\n([\s\S]*?)<!-- end code -->/g,
    (_, block: string) => {
      const { html, found } = blocks(block);
      return html + missing(found, (name) => `This guide has no code in ${name} yet`);
    },
  );
}

/** For who has chosen a language in which an extension does not exist yet: TypeScript has none. */
export function withoutExtension(what: string): string {
  const { id, name } = languages.find((language) => language.id === 'typescript')!;
  return `<p class="in-language not-here" data-lang="${id}">${what} has no package for ${name} yet.</p>\n\n`;
}

/** Code below a line such as "In Python, with the package:", for who has chosen that language. */
export function codeOf(text: string): string {
  const names = languages.map((l) => l.name.replaceAll('+', '\\+')).join('|');
  return text.replace(
    new RegExp(`^In (${names})[^\\n]*:\\n\\n(\`\`\`[\\s\\S]*?\\n\`\`\`)$`, 'gm'),
    (block, name) => `<div class="in-language" data-lang="${languages.find((l) => l.name === name)!.id}">\n\n${block}\n\n</div>`,
  );
}

/**
 * The code that a guide has for each platform, in one `<details>` for each
 * between two comments, as blocks that the choice of the platform shows.
 */
export function byPlatform(text: string): string {
  return text.replace(
    /<!-- platforms: [^>]*-->\n([\s\S]*?)<!-- end platforms -->/g,
    (_, block: string) => {
      const buttons = platforms
        .map((p) => `<button type="button" data-choose-system="${p.id}" aria-pressed="false">${p.system || 'Browser'}</button>`)
        .join('');
      let result = `<div class="systems needs-script" role="group" aria-label="Platform of the code">${buttons}</div>\n\n`;
      const seen = new Set<string>();
      for (const [, summary, body] of block.matchAll(/<details>\n<summary>(.+?)<\/summary>\n([\s\S]*?)<\/details>/g)) {
        const name = summary!.split(',')[0]!;
        const platform = platforms.find((p) => (p.system || 'Browser') === name);
        if (!platform) throw new Error(`no platform is named ${summary}`);
        seen.add(platform.id);
        const { html, found } = blocks(body!);
        const without = languages.filter((l) => !found.includes(l.id));
        const there = [...new Set(found)].map((id) => languages.find((l) => l.id === id)!.name);
        const note = without
          .map((l) => {
            const text =
              platform.id === 'web'
                ? 'In a browser an application is written in Rust.'
                : `The guide has no code in ${l.name} for this. It has some in ${list(there)}.`;
            return `<p class="in-language not-here" data-lang="${l.id}">${text}</p>\n\n`;
          })
          .join('');
        result += `<div class="on-platform" data-on="${platform.id}">\n\n<p class="platform-name">${summary}</p>\n\n${html}${note}</div>\n\n`;
      }
      if (seen.size !== platforms.length) throw new Error(`a block has the platforms ${[...seen].join(', ')} only`);
      return result;
    },
  );
}
