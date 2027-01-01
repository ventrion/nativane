// What has a name, for the search: it comes before all that only mentions it.
import type { APIRoute } from 'astro';
import { api, kindUrl, propertiesOf } from '../lib/data.ts';
import { slug } from '../lib/repo.ts';

export const GET: APIRoute = async () => {
  const data = await api();
  const entries: { names: string[]; title: string; url: string }[] = [];
  const words = (text: string) => text.match(/[A-Za-z_][A-Za-z0-9_]*(?=\(|$)/g) ?? [];
  const add = (names: string[], title: string, url: string) =>
    entries.push({ names: [...new Set(names)], title, url });

  for (const kind of data.kinds) add([kind.name, slug(kind.name)], kind.name, kindUrl(kind.name));

  const owners = (key: string) =>
    data.kinds.filter((kind: any) =>
      propertiesOf(data, kind).some((group) => group.properties.some((p: any) => p.key === key)),
    );
  for (const property of data.properties) {
    const names = [
      property.name,
      ...Object.values(property.languages).flatMap((l: any) => l.setters.flatMap((s: string) => words(s.split('(')[0]!))),
    ];
    const kinds = owners(property.key);
    if (kinds.length <= 3) {
      for (const kind of kinds) {
        add(names, `${property.name}, a property of ${kind.name}`, `${kindUrl(kind.name)}#property-${property.key}`);
      }
    } else {
      add(names, `${property.name}, a property of many kinds`, `/docs/controls/#property-${property.key}`);
    }
  }
  for (const method of data.methods) {
    const names = [method.name, ...Object.values<string>(method.languages).map((s) => s.split('(')[0]!.split('.').at(-1)!)];
    const [only, ...more] = method.kinds;
    add(
      names,
      `${method.name}, a method`,
      only && !more.length ? `${kindUrl(only)}#method-${method.name}` : `/docs/controls/#method-${method.name}`,
    );
  }
  for (const event of data.events) {
    add([event.name, `on_${event.name}`], `${event.name}, an event`, `/docs/controls/#event-${event.name}`);
  }
  for (const found of data.enums) add([found.name], `${found.name}, an enum`, `/docs/controls/#enum-${slug(found.name)}`);
  for (const record of data.records) {
    add([record.name], `${record.name}, a method of records`, `/docs/controls/#record-${record.name}`);
  }
  add(['canvas', 'Canvas', 'chart', 'diagram', 'nativane-canvas'], 'The canvas', '/docs/canvas/');
  add(['browser view', 'Browser', 'webview', 'web page', 'nativane-browser'], 'The browser view', '/docs/browser/');
  add(['vcpkg', 'conan', 'pkg-config', 'FetchContent', 'find_package', 'install'], 'Install Nativane for C++', '/docs/install-cpp/');
  add(['extension', 'extensions'], 'Write an extension', '/docs/extensions/');
  add(['embed', 'embedding', 'start', 'widget'], 'Put Nativane into an application that you have', '/docs/guides/embedding/');
  return new Response(JSON.stringify(entries));
};
