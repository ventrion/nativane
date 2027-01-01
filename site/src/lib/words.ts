// What a search engine and a link in a chat show of a page.

/** Text without the marks of Markdown. */
export const bare = (text: string): string =>
  text
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/[`*_]{1,2}(\S[^`*]*?)[`*_]{1,2}/g, '$1')
    .replace(/\s+/g, ' ')
    .trim();

/** Not longer than `most`, and ends with a whole word. */
export function clip(text: string, most: number): string {
  if (text.length <= most) return text;
  const cut = text.slice(0, most - 1);
  return `${cut.slice(0, cut.lastIndexOf(' ')).replace(/[\s,;:.]+$/, '')}…`;
}

/** The first paragraph of a document that is a text, and no heading or list. */
export const opening = (body: string): string =>
  bare(
    body
      .replace(/<!--[\s\S]*?-->/g, '')
      .split(/\n\s*\n/)
      .map((part) => part.trim())
      .find((part) => /^[A-Za-z`*[]/.test(part) && !/^\* /.test(part) && part.length > 40) ?? '',
  );
