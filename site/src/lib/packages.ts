// The packages of this project, and the commands that install them. A name that
// nobody has registered yet may be taken by somebody else, so a page does not
// tell anybody to install it: src/data/packages.json says what is published.

export type Package = {
  language: string;
  registry: string;
  name: string;
  install: string | null;
  published: boolean;
  /** The page on the recipes in the repository, for a registry that has no package. */
  recipes?: string;
};

/** Whether this is the command for a package that is not there yet. */
export const isPlanned = (command: string, packages: Package[]): boolean =>
  packages.some((entry) => !entry.published && entry.install === command.trim());

/** The commands in a text that install something of this project that is not published. */
export function unpublished(text: string, packages: Package[]): string[] {
  // The same name stands for another package in each registry.
  const registry = (command: string) => (/^(pip|uv)/.test(command) ? 'python' : command.split(' ')[0]!);
  const key = (command: string, name: string) => `${registry(command)} ${name}`;
  const published = new Set(
    packages
      .filter((entry) => entry.published && entry.install)
      .map(({ install }) => key(install!, install!.split(' ').findLast((word) => !word.startsWith('-'))!)),
  );
  // The command `nativane` is released together with the crate.
  if (published.has('cargo nativane')) published.add('cargo nativane-cli');
  const command =
    /(?:cargo (?:add|install)|(?:pip3?|uv) (?:pip )?(?:install|add)|npm (?:install|add)|dotnet add package|go (?:get|install))(?: -[\w=-]+)*\s+((?:@?[Nn]ativane|github\.com\/ventrion\/nativane)[\w./-]*)/g;
  return [...text.matchAll(command)]
    .filter(([whole, name]) => !published.has(key(whole, name!.replace(/[./-]+$/, ''))))
    .map(([whole]) => whole.replace(/\s+/g, ' '));
}
