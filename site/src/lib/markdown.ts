// Markdown to HTML at build time, with the code coloured by class names that
// the style sheet fills, and the links to files of the repository rewritten.
import { createMarkdownProcessor } from '@astrojs/markdown-remark';
import { createCssVariablesTheme } from 'shiki';
import languages from '../data/languages.json';
import { resolve } from './routes.ts';

type Node = {
  type: string;
  tagName?: string;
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

function rewrite() {
  return (tree: Node, file: { data: { astro?: { frontmatter?: Record<string, string> } } }) => {
    const { from, whole } = file.data.astro?.frontmatter ?? {};
    const tables: [Node, number][] = [];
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

/**
 * The code of a guide, which stands for the languages one after the other
 * between two comments, as blocks that the choice of the language shows.
 */
export function byLanguage(text: string): string {
  return text.replace(
    /<!-- code: [^>]*-->\n([\s\S]*?)<!-- end code -->/g,
    (_, block: string) => {
      const parts = block.split(/^\*\*(.+?)\*\*$/m);
      let result = '';
      for (let at = 1; at < parts.length; at += 2) {
        const language = languages.find((l) => l.name === parts[at]);
        if (!language) throw new Error(`no language is named ${parts[at]}`);
        result += `<div class="in-language" data-lang="${language.id}">\n\n**${language.name}**\n\n${parts[at + 1]!.trim()}\n\n</div>\n\n`;
      }
      return result;
    },
  );
}
