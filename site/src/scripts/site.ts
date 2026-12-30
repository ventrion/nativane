// All that the site runs in a browser: the choice of the language and of the
// platform, the search and the start of a program in the page.

const root = document.documentElement;

// ---- the language and the platform ----
/** Buttons that say what all code of the site is shown in. */
function choice(key: 'language' | 'system', buttons: HTMLButtonElement[], value: (button: HTMLButtonElement) => string) {
  const show = () => {
    for (const button of buttons) {
      button.setAttribute('aria-pressed', String(value(button) === root.dataset[key]));
    }
  };
  for (const button of buttons) {
    button.addEventListener('click', () => {
      // Blocks above the button change their height: it stays where it is.
      const before = button.getBoundingClientRect().top;
      root.dataset[key] = value(button);
      scrollBy({ top: button.getBoundingClientRect().top - before, behavior: 'instant' });
      try {
        localStorage.setItem(key, value(button));
      } catch {
        // Then the choice holds for this page only.
      }
      show();
    });
  }
  // A page that comes back from the history may have another choice by now.
  addEventListener('pageshow', () => {
    try {
      root.dataset[key] = localStorage.getItem(key) || root.dataset[key];
    } catch {
      // As above.
    }
    show();
  });
}
const all = (selector: string) => [...document.querySelectorAll<HTMLButtonElement>(selector)];
choice('language', all('[data-choose]'), (button) => button.dataset.choose!);
choice('system', all('[data-choose-system]'), (button) => button.dataset.chooseSystem!);

// ---- the pages ----
// The place where the reader is, in the middle of the list.
const side = document.querySelector<HTMLElement>('.side');
const current = side?.querySelector<HTMLElement>('[aria-current]');
if (side && current && side.scrollHeight > side.clientHeight) {
  side.scrollTop = current.getBoundingClientRect().top - side.getBoundingClientRect().top - side.clientHeight / 2;
}

// ---- the search ----
type Result = { url: string; title: string };
type Name = Result & { names: string[] };

const plain = (text: string) => text.toLowerCase().replace(/[^a-z0-9]/g, '');
let loaded: Promise<[Name[], any]> | undefined;
const load = () =>
  (loaded ??= Promise.all([
    fetch('/search-names.json').then((answer) => answer.json()),
    // Made by Pagefind after the build.
    // The index is small enough to be searched without a worker, which would be
    // one more file to load.
    import(/* @vite-ignore */ `${location.origin}/pagefind/pagefind.js`).then((pagefind) =>
      pagefind.createInstance({ noWorker: true }),
    ),
  ]));

/** What is named so comes first, then what Pagefind finds in the text. */
async function search(query: string): Promise<Result[]> {
  const [names, pagefind] = await load();
  const wanted = plain(query);
  if (!wanted) return [];
  const results: Result[] = names.filter((entry) => entry.names.some((n) => plain(n) === wanted));
  const found = await pagefind.search(query);
  for (const result of await Promise.all(found.results.slice(0, 6).map((r: any) => r.data()))) {
    if (!results.some((known) => known.url.split('#')[0] === result.url)) {
      results.push({ url: result.url, title: result.meta.title });
    }
  }
  return results;
}
Object.assign(window, { nativaneSearch: search });

const form = document.querySelector<HTMLFormElement>('form.search');
if (form) {
  const input = form.querySelector('input')!;
  const box = form.querySelector<HTMLElement>('.results')!;
  const list = box.querySelector('ol')!;
  const status = box.querySelector('.status')!;
  let turn = 0;
  const update = async () => {
    const mine = ++turn;
    let results: Result[];
    try {
      results = await search(input.value);
    } catch {
      box.hidden = false;
      status.textContent = 'The search could not be loaded.';
      return;
    }
    if (mine !== turn) return;
    box.hidden = !input.value.trim();
    status.textContent = results.length ? `${results.length} results` : 'Nothing found';
    list.replaceChildren(
      ...results.map((result) => {
        const item = document.createElement('li');
        const link = document.createElement('a');
        link.href = result.url;
        link.textContent = result.title;
        item.append(link);
        return item;
      }),
    );
  };
  input.addEventListener('focus', () => void load().catch(() => {}), { once: true });
  input.addEventListener('input', () => void update());
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    void update().then(() => list.querySelector('a')?.click());
  });
  form.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') {
      input.value = '';
      box.hidden = true;
    }
  });
}

// ---- a program in the page ----
for (const figure of document.querySelectorAll<HTMLElement>('[data-program]')) {
  const name = figure.dataset.program!;
  const run = figure.querySelector<HTMLButtonElement>('[data-run]')!;
  const asks = [...figure.querySelectorAll<HTMLButtonElement>('[data-ask]')];
  const answer = figure.querySelector<HTMLElement>('.answer');
  let frame: HTMLIFrameElement;
  let id = 0;
  run.addEventListener('click', () => {
    run.disabled = true;
    frame = document.createElement('iframe');
    frame.title = `The program ${name}`;
    frame.src = `/programs/${name}/`;
    figure.querySelector('.stage')!.append(frame);
  });
  addEventListener('message', (event) => {
    if (event.origin === location.origin && event.source === frame?.contentWindow) {
      for (const button of asks) button.disabled = false;
    }
  });
  for (const button of asks) {
    button.addEventListener('click', async () => {
      const program = frame.contentWindow as any;
      const request = { jsonrpc: '2.0', id: ++id, method: button.dataset.ask };
      const response = await program.__nativane__(JSON.stringify(request));
      answer!.hidden = false;
      answer!.textContent = JSON.stringify(JSON.parse(response).result, null, 2);
    });
  }
}
