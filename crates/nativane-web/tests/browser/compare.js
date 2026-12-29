// Compares the core's layout with Chromium's, in one page: random trees from a
// seed, built once through the core with the headless backend
// (examples/compare.rs) and once as the CSS of the architecture document,
// section 5. Also compares the core's layout with its own after resizes. Used
// by compare.spec.js.
//
// A tree is `[kind, properties, ...children]` with the names of the API spec,
// and starts at a Window or at a `Root`: a content area of exactly the size the
// host reports for a root that is no Window.
import init, { core_layout, core_resized } from '/pkg/compare.js';
import initFixture, { Fixture } from '/pkg/fixture.js';

export const load = async () => {
  checkBars();
  await Promise.all([init(), initFixture()]);
};

// LayoutUnit of Chromium is 1/64 px, and every level may be off by one.
const TOLERANCE = 0.1;

// ---------------------------------------------------------------- the CSS ----

// The table "As CSS", written here and not taken from the web backend.
const EVERY_NODE = 'box-sizing:border-box;margin:0;padding:0;border:0;overflow:visible;position:static;';
const ALIGN = { start: 'flex-start', center: 'center', end: 'flex-end', stretch: 'stretch' };
const ALIGN_SELF = { auto: 'auto', ...ALIGN };
const JUSTIFY = { start: 'flex-start', center: 'center', end: 'flex-end', space_between: 'space-between' };

const px = (value) => `${value}px`;

// The size on its axis of a ScrollView that fills its parent, whatever is in it.
const FILLING = 100;

// Around a tree is nothing.
const NOTHING = ['', {}];

/**
 * Whether the tree is a ScrollView that fills this parent along its own axis: by `grow`
 * along the main axis of the parent, by `stretch` across it.
 */
const isFilling = ([kind, { grow = 0, axis = 'vertical', align_self = 'auto' }], [parent, { align }]) => {
  if (kind !== 'ScrollView' || (parent !== 'Column' && parent !== 'Row')) return false;
  if ((parent === 'Column') === (axis === 'vertical')) return grow > 0;
  return (align_self === 'auto' ? align : align_self) === 'stretch';
};

/** The same for one that scrolls vertically. Around it nothing gives way. */
const isFirm = (tree, parent) => isFilling(tree, parent) && tree[1].axis !== 'horizontal';

/** Whether a ScrollView that scrolls vertically, but does not do that, is shown in the tree, or is it. */
const isLimp = (tree, parent) => {
  const [kind, { visible = true, axis = 'vertical' }, ...children] = tree;
  return visible && !isFirm(tree, parent)
    && ((kind === 'ScrollView' && axis === 'vertical') || children.some((child) => isLimp(child, tree)));
};

/** Where a child of a Grid lies in the height of its row. */
const inHeight = ([kind, { align_self = 'auto' }], align = 'start') => {
  if (align_self !== 'auto') return align_self;
  return kind === 'Separator' ? 'stretch' : align;
};

/** The columns of a Grid and the cell of each child, as section 5 says. */
function place({ columns = 1 }, children) {
  const count = Math.min(Math.floor(columns), 1000);
  const factors = Array(count).fill(0);
  let row = 0;
  let column = 0;
  const cells = children.map(([, { visible = true, grow = 0, column_span = 1 }]) => {
    if (!visible) return null;
    const span = Math.min(Math.floor(column_span), count);
    if (column + span > count) {
      row++;
      column = 0;
    }
    const cell = { row, column, span };
    if (span === 1) factors[column] = Math.max(factors[column], grow);
    column += span;
    return cell;
  });
  const smallest = Math.min(...factors.filter((factor) => factor > 0));
  const template = factors.map((factor) => (factor > 0 ? `${Math.fround(factor / smallest)}fr` : 'auto')).join(' ');
  return { template, cells };
}

/** The box of a cell of a Grid, with its child in it. */
function cellAround(node, child, cell, align) {
  const around = document.createElement('div');
  const justify = { center: 'center', end: 'flex-end' }[inHeight(child, align)] ?? 'flex-start';
  let css = `${EVERY_NODE}display:flex;flex-direction:column;flex-wrap:nowrap;align-items:flex-start;`
    + `justify-content:${justify};min-width:auto;min-height:auto;`;
  if (cell) {
    css += `grid-row:${cell.row + 1};grid-column:${cell.column + 1} / span ${cell.span};`;
    if (cell.span > 1) css += 'width:0;min-width:100%;';
  } else {
    css += 'display:none;';
  }
  around.style.cssText = css;
  around.append(node);
  // In its cell the child is as in a Column: `grow` fills the width, and `shrink` has no say.
  const [, { grow = 0, height }] = child;
  const fills = inHeight(child, align) === 'stretch' && height === undefined ? 1 : 0;
  node.style.alignSelf = grow > 0 ? 'stretch' : 'flex-start';
  node.style.flexGrow = fills;
  node.style.flexShrink = fills;
  return around;
}

function cssOf(kind, properties, limp, fills) {
  let css = EVERY_NODE;
  const {
    width, height, min_width, min_height, max_width, max_height,
    grow = 0, shrink = 1, align_self = 'auto', visible = true,
    gap = 0, padding = [0, 0, 0, 0], align = 'start', justify = 'start', wrap = true,
  } = properties;
  if (kind === 'Column' || kind === 'Row') {
    css += `display:flex;flex-direction:${kind.toLowerCase()};flex-wrap:nowrap;`;
    css += `gap:${px(gap)};padding:${padding.map(px).join(' ')};`;
    css += `align-items:${ALIGN[align]};justify-content:${JUSTIFY[justify]};`;
  } else if (kind === 'Grid') {
    css += 'display:grid;grid-auto-rows:max-content;justify-content:start;align-content:start;';
    css += `gap:${px(gap)};padding:${padding.map(px).join(' ')};`;
  } else if (kind === 'Tabs') {
    css += 'display:flex;flex-direction:column;overflow:clip;';
  } else if (kind === 'Tab') {
    // Which one is shown makes no difference.
    return `${css}grid-area:1 / 1;display:${visible ? 'flex' : 'none'};flex-direction:column;`
      + 'align-items:stretch;min-height:0;overflow:clip;';
  } else if (kind === 'ScrollView') {
    // The one column of the grid has no min-content width, and else that of its content.
    css += properties.axis === 'horizontal' && !fills
      ? 'display:grid;grid-template:minmax(0,1fr) / minmax(0,1fr);'
      : `display:flex;flex-direction:${properties.axis === 'horizontal' ? 'row' : 'column'};`;
  } else {
    css += 'display:block;';
  }
  // A Separator has no length unless it is stretched.
  const own = kind === 'Separator' && align_self === 'auto' ? 'stretch' : ALIGN_SELF[align_self];
  css += `flex-grow:${grow};flex-shrink:${shrink};flex-basis:auto;align-self:${own};`;
  const isView = kind === 'ScrollView';
  const isSideways = isView && properties.axis === 'horizontal';
  const sizes = {
    width, height,
    'min-width': min_width ?? (isSideways ? 0 : undefined),
    // A Grid never gets lower than its rows.
    'min-height': min_height ?? ((limp && kind !== 'Grid') || (isView && !isSideways) ? 0 : undefined),
  };
  for (const [name, value] of Object.entries(sizes)) css += `${name}:${value === undefined ? 'auto' : px(value)};`;
  for (const [name, value] of Object.entries({ 'max-width': max_width, 'max-height': max_height })) {
    css += `${name}:${value === undefined ? 'none' : px(value)};`;
  }
  if (kind === 'Label') css += `white-space:${wrap ? 'pre-wrap' : 'pre'};overflow-wrap:normal;${FONT}`;
  if (!visible) css += 'display:none;';
  return css;
}

// ------------------------------------------------------- the text metric ----

// That of the headless backend: a character is 8 wide and a line 16 high. No
// glyph has a width of its own at size 0, so the spacing is all there is.
const FONT = 'font:0px/16px monospace;letter-spacing:8px;word-spacing:0;';

/** The content of a leaf that is no Label: a box of the size the metric gives. */
function controlSize(kind, { text = '', options = [] }) {
  const line = [...text].length * 8;
  switch (kind) {
    case 'Select':
      return [Math.max(0, ...options.map((option) => [...option].length * 8)) + 32, 24];
    case 'RadioGroup': {
      const widest = Math.max(0, ...options.map((option) => [...option].length * 8));
      return options.length === 0 ? [0, 0] : [24 + widest, 20 * options.length - 4];
    }
    case 'Button':
      return [line + 16, 24];
    case 'TextInput':
      return [160, 24];
    case 'TextArea':
      return [160, 72];
    case 'Checkbox':
      return [text === '' ? 16 : 24 + line, 16];
    case 'Toggle':
      return [text === '' ? 32 : 40 + line, 16];
    case 'Slider':
      return [160, 16];
    case 'ProgressBar':
      return [160, 8];
    case 'Separator':
      return [1, 1];
    case 'NativeHost':
      return [32, 32];
    default:
      return null;
  }
}

// The bar of the headless backend.
const BAR = document.createElement('style');
BAR.textContent = '::-webkit-scrollbar { width: 12px; height: 12px; }';

/**
 * Throws unless a bar takes the room here that it takes in the core. With the bars hidden,
 * as Playwright has Chromium do, a horizontal ScrollView keeps no room at all, while a
 * vertical one keeps its gutter, and nearly every tree with a horizontal one differs.
 */
function checkBars() {
  const box = document.body.appendChild(document.createElement('div'));
  const scroller = document.createElement('div');
  scroller.style.cssText = 'width:50px;height:50px;overflow:scroll hidden';
  box.append(BAR.cloneNode(true), scroller);
  const room = scroller.offsetHeight - scroller.clientHeight;
  box.remove();
  if (room !== 12) {
    throw new Error(`a bar takes ${room} px here and not 12: launch without --hide-scrollbars`);
  }
}

/** What scrolls in a ScrollView, and in it what cuts off the content across the axis. */
function scroller(view, axis, fills) {
  const isVertical = axis === 'vertical';
  const outer = view.appendChild(document.createElement('div'));
  const direction = `display:flex;flex-direction:${isVertical ? 'column' : 'row'};`;
  outer.style.cssText = `${EVERY_NODE}${direction}flex:1 1 ${isVertical && fills ? px(FILLING) : 'auto'};min-width:0;min-height:0;`
    + (!isVertical && fills ? `contain:inline-size;contain-intrinsic-width:${px(FILLING)};` : '')
    + (isVertical ? 'overflow:hidden auto;scrollbar-gutter:stable;' : 'overflow:scroll hidden;');
  const inner = outer.appendChild(document.createElement('div'));
  inner.style.cssText = `${EVERY_NODE}${direction}flex:1 0 auto;align-items:stretch;`
    + `overflow:${isVertical ? 'clip visible' : 'visible clip'};`;
  return inner;
}

// The row of tabs of the headless backend, and its frame around the pages.
const TAB_ROW = 30;
const TABS_FRAME = 2;
const tabWidth = ({ text = '' }) => [...text].length * 8 + 16;

/** The row of tabs, and below it what holds the pages, all in the same place. */
function pages(node, tabs) {
  const row = node.appendChild(document.createElement('div'));
  row.style.cssText = `${EVERY_NODE}flex:none;display:grid;grid-template:auto / minmax(0,1fr);`;
  const inner = row.appendChild(document.createElement('div'));
  inner.style.cssText = `${EVERY_NODE}display:flex;overflow:auto hidden;scrollbar-width:none;height:${px(TAB_ROW)};`;
  for (const [, properties] of tabs.filter(([, { visible = true }]) => visible)) {
    inner.appendChild(document.createElement('div')).style.cssText = `flex:none;width:${px(tabWidth(properties))};`;
  }
  const place = node.appendChild(document.createElement('div'));
  place.style.cssText = `${EVERY_NODE}flex:1 1 auto;min-height:0;display:grid;grid-template:minmax(0,1fr) / 100%;`
    + `border:solid;border-width:0 ${px(TABS_FRAME)} ${px(TABS_FRAME)};`;
  return place;
}

/** The child of a Window or ScrollView fills it, unless it has a size on its axis. */
function fill(node, size, shrinks) {
  const fills = size === undefined ? 1 : 0;
  node.style.alignSelf = 'auto';
  node.style.flexGrow = fills;
  node.style.flexShrink = shrinks ? fills : 0;
}

function element(tree, parent, isInside = false) {
  const [kind, properties, ...children] = tree;
  const node = document.createElement('div');
  const fills = isFilling(tree, parent);
  isInside ||= isFirm(tree, parent);
  node.style.cssText = cssOf(kind, properties, !isInside && isLimp(tree, parent), fills);
  if (kind === 'ScrollView') {
    const { axis = 'vertical' } = properties;
    node.inner = scroller(node, axis, fills);
    for (const child of children) {
      const content = node.inner.appendChild(element(child, tree, isInside));
      fill(content, axis === 'vertical' ? child[1].height : child[1].width, false);
    }
    return node;
  }
  if (kind === 'Tabs') {
    node.inner = pages(node, children);
    for (const child of children) node.inner.appendChild(element(child, tree, isInside)).base = node;
    return node;
  }
  if (kind === 'Tab') {
    for (const child of children) fill(node.appendChild(element(child, tree, isInside)), child[1].height, true);
    return node;
  }
  if (kind === 'Label') {
    const { text = '' } = properties;
    node.textContent = text;
    // As section 5 says: a browser gives such a line no height.
    if (text === '' || text.endsWith('\n')) {
      const mark = node.appendChild(document.createElement('span'));
      mark.style.letterSpacing = '0';
      mark.textContent = '\u200b';
    }
  }
  const size = controlSize(kind, properties);
  if (size) {
    // The border and padding of a control are a part of its size.
    const { control_padding: padding = 0, control_border: border = 0 } = properties;
    let control = node;
    // As section 5 says: such a control fills an element without them, which is
    // the item of the layout.
    if (['Button', 'TextInput', 'TextArea', 'Select'].includes(kind)) {
      node.style.display = properties.visible === false ? 'none' : 'flex';
      node.style.flexDirection = 'column';
      control = node.appendChild(document.createElement('div'));
      control.style.cssText = `${EVERY_NODE}flex:1 1 auto;min-width:0;min-height:0`;
    }
    control.style.padding = px(padding);
    control.style.border = `${px(border)} solid`;
    const [width, height] = size.map((side) => side - 2 * (padding + border));
    const content = control.appendChild(document.createElement('div'));
    content.style.cssText = `width:${px(width)};height:${px(height)}`;
  }
  if (kind === 'Image' && properties.data) {
    // As section 5 says: as wide as the picture by nature, and as high as that
    // makes it at the width that it gets.
    const [width, height] = properties.data;
    const [across, down] = [0, 1].map(() => node.appendChild(document.createElement('div')));
    across.style.cssText = `width:${px(width)}`;
    down.style.cssText = `width:100%;aspect-ratio:${width}/${height}`;
  }
  if (kind === 'Grid') {
    const { template, cells } = place(properties, children);
    node.style.gridTemplateColumns = template;
    node.items = children.map((child) => element(child, tree, isInside));
    node.append(...node.items.map((item, i) => {
      item.around = cellAround(item, children[i], cells[i], properties.align);
      return item.around;
    }));
    return node;
  }
  node.append(...children.map((child) => element(child, tree, isInside)));
  return node;
}

/** The elements of the children of the node that an element stands for. */
const childrenOf = (node) =>
  node.items ?? [...(node.inner ?? node).children].filter((inner) => inner.dataset.node);

// ------------------------------------------------------------ comparison ----

const same = (a, b) =>
  a === null || b === null ? a === b : a.every((value, i) => Math.abs(value - b[i]) <= TOLERANCE);

/** The content area of a Window with its child, and the nodes in the order of the tree. */
function area(tree) {
  const [, , ...children] = tree;
  const box = document.createElement('div');
  box.style.cssText = `${EVERY_NODE}position:absolute;left:0;top:0;display:flex;flex-direction:column;align-items:stretch;justify-content:flex-start;`;
  const nodes = [box];
  for (const child of children) {
    const node = element(child, tree);
    fill(node, child[1].height, true);
    box.append(node);
    const collect = (of) => {
      nodes.push(of);
      childrenOf(of).forEach(collect);
    };
    mark(node, child);
    collect(node);
  }
  return { box, nodes };
}

// Tells the elements of nodes from those of their content.
function mark(node, [, , ...children]) {
  node.dataset.node = 'true';
  const all = [...(node.inner ?? node).children];
  const inner = node.items ?? all.slice(all.length - children.length);
  children.forEach((child, index) => mark(inner[index], child));
}

/**
 * The contents of the ScrollViews that do not count for the least height of a Window:
 * those that can be flat, as everything around them can get lower with them.
 */
function flat(node, tree, isFree = true, parent = NOTHING) {
  const [kind, properties, ...children] = tree;
  // Nothing in a Grid makes it lower.
  if (!isFree || isFirm(tree, parent) || properties.visible === false || kind === 'Grid') return [];
  const { axis = 'vertical', align = 'start' } = properties;
  if (kind === 'ScrollView' && axis === 'vertical') return [node.inner];
  const all = childrenOf(node);
  return children.flatMap((child, index) => {
    const { height, shrink = 1, align_self = 'auto' } = child[1];
    const placed = align_self === 'auto' ? align : align_self;
    const isLoose = ['Window', 'Root', 'ScrollView', 'Tabs', 'Tab'].includes(kind)
      || (kind === 'Row' ? placed === 'stretch' : shrink > 0);
    return flat(all[index], child, height === undefined && isLoose, tree);
  });
}

/**
 * Lays out each tree in both engines. Returns for each the lines that differ,
 * or null.
 */
export function compare(trees) {
  const cases = trees.map((tree) => {
    const core = core_layout(tree);
    return { tree, core: [...core], ...area(tree) };
  });
  const root = document.body.appendChild(document.createElement('div'));
  root.append(BAR, ...cases.map((c) => c.box));

  // The sizes of the Windows, each step for all trees, so that the page is laid
  // out only once for it.
  const step = (width, height, read) => {
    cases.forEach((c) => {
      c.box.style.width = width(c);
      c.box.style.height = height(c);
    });
    cases.forEach((c) => read(c, c.box.getBoundingClientRect()));
  };
  const auto = () => 'auto';
  step(() => 'max-content', auto, (c, rect) => { c.width = c.tree[1].width ?? rect.width; });
  step(() => 'min-content', auto, (c, rect) => { c.minWidth = rect.width; });
  step((c) => px(c.width), auto, (c, rect) => { c.height = c.tree[1].height ?? rect.height; });
  const flattened = cases.flatMap((c) => flat(c.box, c.tree));
  const fixed = flattened.map((content) => content.style.cssText);
  for (const content of flattened) content.style.cssText += 'flex:none;height:0;';
  step((c) => px(Math.max(c.width, c.minWidth)), auto, (c, rect) => {
    c.minHeight = rect.height;
    // A Window is not smaller than its minimum.
    if (c.tree[0] === 'Window') {
      c.width = Math.max(c.width, c.minWidth);
      c.height = Math.max(c.height, c.minHeight);
    }
  });
  flattened.forEach((content, index) => { content.style.cssText = fixed[index]; });
  cases.forEach((c) => {
    c.box.style.width = px(c.width);
    c.box.style.height = px(c.height);
  });

  const results = cases.map((c) => {
    // A Root has no node for its area.
    if (c.tree[0] === 'Root') c.core = [0, 0, c.width, c.height, ...c.core];
    if (c.core.length !== c.nodes.length * 4 + 2) throw new Error(`not the same nodes: ${JSON.stringify(c.tree)}`);
    const chromium = [];
    for (const [index, node] of c.nodes.entries()) {
      if (index === 0) chromium.push([0, 0, c.width, c.height]);
      else if (node.getClientRects().length === 0) chromium.push(null);
      else {
        const rect = node.getBoundingClientRect();
        // A cell is no node, nor is what holds the pages of Tabs.
        const parent = (node.base ?? (node.around ?? node).parentElement).getBoundingClientRect();
        chromium.push([rect.x - parent.x, rect.y - parent.y, rect.width, rect.height]);
      }
    }
    const core = chromium.map((_, index) => {
      const frame = [...c.core.slice(index * 4, index * 4 + 4)];
      return frame.some(Number.isNaN) ? null : frame;
    });
    core.push([...c.core.slice(-2)]);
    chromium.push([c.minWidth, c.minHeight]);
    if (core.every((frame, i) => same(frame, chromium[i]))) return null;
    return { core, chromium };
  });
  root.remove();
  return results;
}

/** A difference as text: the tree, and both frames of every node. */
export function describe(tree, { core, chromium }, [left, right] = ['core', 'chromium']) {
  const names = [];
  const name = ([kind, , ...children], depth) => {
    names.push(`${'  '.repeat(depth)}${kind}`);
    children.forEach((child) => name(child, depth + 1));
  };
  name(tree[0] === 'Root' ? ['area', {}, ...tree.slice(2)] : tree, 0);
  names.push('minimum size');
  const show = (frame) => (frame ? frame.map((value) => +value.toFixed(3)).join(' ') : '-');
  const lines = names.map((node, i) => {
    const [ours, theirs] = [show(core[i]), show(chromium[i])];
    return `  ${node.padEnd(24)} ${left} ${ours.padEnd(22)} ${ours === theirs ? '' : `${right} ${theirs}`}`;
  });
  return `${JSON.stringify(tree)}\n${lines.join('\n')}`;
}

// ------------------------------------------------------------- generator ----

// mulberry32: small, and the same everywhere.
function random(seed) {
  let state = seed >>> 0;
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const below = (n) => Math.floor(next() * n);
  return {
    below,
    between: (low, high) => low + below(high - low + 1),
    chance: (p) => next() < p,
    of: (values) => values[below(values.length)],
  };
}

const FACTORS = [0, 0.1, 0.25, 0.3, 0.5, 0.7, 1, 1, 1, 2, 3, 10];
const ALIGNS = ['start', 'center', 'end', 'stretch'];
const JUSTIFIES = ['start', 'center', 'end', 'space_between'];
const LEAVES = [
  'Label', 'Label', 'Label', 'Button', 'TextInput', 'TextArea', 'Checkbox', 'Toggle', 'Slider',
  'ProgressBar', 'Select', 'RadioGroup', 'Separator', 'NativeHost', 'Image',
];

// Words and spaces, which is all the headless backend breaks at.
function text(r, breaks) {
  const word = () => 'abcdefghij'.slice(0, r.between(1, r.chance(0.1) ? 10 : 5));
  let result = r.chance(0.05) ? ' '.repeat(r.between(1, 3)) : '';
  for (let words = r.between(0, 8); words > 0; words--) {
    result += word();
    if (words > 1) result += breaks && r.chance(0.08) ? '\n' : ' '.repeat(r.chance(0.1) ? r.between(2, 4) : 1);
  }
  if (r.chance(0.08)) result += ' '.repeat(r.between(1, 3));
  if (breaks && r.chance(0.05)) result += '\n';
  return result;
}

// Different ones, as a Select takes them.
const options = (r) => ['ab', 'cdefgh', 'ijklmnopqrstu'].filter(() => r.chance(0.6));

// Mostly whole pixels, sometimes quarters.
const length = (r, high) => r.between(0, high) + (r.chance(0.05) ? r.of([0.25, 0.5, 0.75]) : 0);

function item(r) {
  const properties = {};
  if (r.chance(0.06)) properties.visible = false;
  for (const name of ['width', 'height']) if (r.chance(0.15)) properties[name] = length(r, 200);
  for (const name of ['min_width', 'min_height']) if (r.chance(0.12)) properties[name] = length(r, 120);
  for (const name of ['max_width', 'max_height']) if (r.chance(0.12)) properties[name] = length(r, 200);
  if (r.chance(0.35)) properties.grow = r.of(FACTORS);
  if (r.chance(0.3)) properties.shrink = r.of(FACTORS);
  if (r.chance(0.2)) properties.align_self = r.of(ALIGNS);
  if (r.chance(0.1)) limit(r, properties, r.of(['width', 'height']));
  // Only a Grid cares.
  if (r.chance(0.2)) properties.column_span = r.of([1, 2, 2, 2.5, 3, 5]);
  return properties;
}

// Often 0 or below 1, which is where taking an item out of a line shows.
const LIMIT_FACTORS = [0, 0, 0.1, 0.25, 0.5, 1, 2];

/**
 * A size and both limits in any order, so often ones that contradict each
 * other, with factors that act on them.
 */
function limit(r, properties, side) {
  for (const name of [side, `min_${side}`, `max_${side}`]) if (r.chance(0.8)) properties[name] = length(r, 150);
  for (const name of ['grow', 'shrink']) properties[name] = r.of(LIMIT_FACTORS);
}

/**
 * The border and padding of a control, which the core does not know of. Of each
 * at most 8 px on a side, so that they fit into every natural size.
 */
function decorate(r, properties) {
  properties.control_padding = length(r, 5);
  properties.control_border = r.between(0, 2);
}

/**
 * A single line of such items. In the deeper trees of `node` too few lines have
 * two of them and space to share.
 */
function line(r) {
  const [kind, side] = r.of([['Row', 'width'], ['Column', 'height']]);
  const items = [];
  for (let count = r.between(2, 4); count > 0; count--) {
    const properties = r.chance(0.3) ? { text: text(r, true) } : {};
    let leaf = properties.text === undefined ? 'Column' : 'Label';
    if (r.chance(0.25)) {
      leaf = r.of(['Button', 'TextInput', 'TextArea', 'Select']);
      decorate(r, properties);
      if (leaf !== 'Button') delete properties.text;
      if (leaf === 'Select') properties.options = options(r);
    }
    limit(r, properties, side);
    items.push([leaf, properties]);
  }
  return ['Window', { [side]: r.between(20, 400) }, [kind, {}, ...items]];
}

function node(r, depth, budget) {
  const properties = item(r);
  if (depth >= 5 || budget.nodes <= 0 || (depth > 0 && r.chance(0.15 + 0.15 * depth))) {
    const kind = r.of(LEAVES);
    if (kind === 'Label') {
      properties.text = text(r, true);
      if (r.chance(0.15)) properties.wrap = false;
    } else if (kind === 'Button' || kind === 'Checkbox' || kind === 'Toggle') {
      properties.text = r.chance(0.2) ? '' : text(r, false);
    }
    if (kind === 'Select' || kind === 'RadioGroup') properties.options = options(r);
    // The size of the picture. Without one an Image is nothing. One that is much
    // higher than wide would show how a browser rounds the width: many times that.
    if (kind === 'Image' && r.chance(0.9)) properties.data = [r.between(50, 150), r.between(50, 150)];
    if (['Button', 'TextInput', 'TextArea', 'Select'].includes(kind)) decorate(r, properties);
    return [kind, properties];
  }
  if (r.chance(0.2)) {
    if (r.chance(0.3)) properties.grow = r.of([0.5, 1, 2]);
    if (r.chance(0.3)) properties.align_self = 'stretch';
    if (r.chance(0.4)) properties.axis = 'horizontal';
    if (budget.nodes-- <= 0 || r.chance(0.05)) return ['ScrollView', properties];
    return ['ScrollView', properties, node(r, depth + 1, budget)];
  }
  if (r.chance(0.15)) {
    const tabs = [];
    for (let count = r.between(0, 4); count > 0; count--) {
      const tab = ['Tab', { text: text(r, false) }];
      if (r.chance(0.1)) tab[1].visible = false;
      if (budget.nodes-- > 0 && r.chance(0.9)) tab.push(node(r, depth + 1, budget));
      tabs.push(tab);
    }
    return ['Tabs', properties, ...tabs];
  }
  const isGrid = r.chance(0.3);
  if (isGrid) properties.columns = r.of([1, 2, 2, 2, 3, 3, 4, 2.5]);
  if (r.chance(0.5)) properties.align = r.of(ALIGNS);
  if (!isGrid && r.chance(0.4)) properties.justify = r.of(JUSTIFIES);
  if (r.chance(0.4)) properties.gap = length(r, 20);
  if (r.chance(0.3)) properties.padding = [0, 0, 0, 0].map(() => length(r, r.chance(0.1) ? 80 : 20));
  const children = [];
  for (let count = r.between(depth === 0 ? 1 : 0, isGrid ? 9 : 5); count > 0 && budget.nodes > 0; count--) {
    budget.nodes--;
    const child = node(r, depth + 1, budget);
    if (isGrid && r.chance(0.2)) child[1].grow = r.of(FACTORS);
    children.push(child);
  }
  return [isGrid ? 'Grid' : r.chance(0.5) ? 'Row' : 'Column', properties, ...children];
}

/**
 * A Grid of controls, as a form is. In the deeper trees of `node` too few have
 * several rows, columns that grow and too little room at once.
 */
function form(r) {
  const columns = r.between(1, 4);
  const properties = { columns };
  if (r.chance(0.6)) properties.gap = length(r, 12);
  if (r.chance(0.2)) properties.padding = [0, 0, 0, 0].map(() => length(r, 20));
  if (r.chance(0.4)) properties.align = r.of(ALIGNS);
  if (r.chance(0.3)) properties.grow = r.of([0.5, 1, 2]);
  const items = [];
  for (let count = r.between(1, 4 * columns); count > 0; count--) {
    const kind = r.of(['Label', 'Label', 'Label', 'TextInput', 'TextArea', 'Button', 'Checkbox', 'Separator', 'Row', 'ScrollView']);
    const item = {};
    if (r.chance(0.35)) item.grow = r.of(FACTORS);
    if (r.chance(0.2)) item.column_span = r.between(2, columns + 1);
    if (r.chance(0.1)) item.visible = false;
    if (r.chance(0.1)) item.shrink = r.of(FACTORS);
    if (r.chance(0.2)) item.align_self = r.of(ALIGNS);
    if (r.chance(0.2)) limit(r, item, r.of(['width', 'height']));
    if (kind === 'Label' || kind === 'Button' || kind === 'Checkbox') item.text = text(r, kind === 'Label');
    if (kind === 'Label' && r.chance(0.1)) item.wrap = false;
    if (['Button', 'TextInput', 'TextArea'].includes(kind)) decorate(r, item);
    let child = [kind, item];
    if (kind === 'Row') {
      child = [kind, item, ['Label', { text: text(r, false) }], ['Button', { text: text(r, false) }]];
    } else if (kind === 'ScrollView') {
      if (r.chance(0.3)) item.axis = 'horizontal';
      child = [kind, item, ['Label', { text: text(r, true) }]];
    }
    items.push(child);
  }
  const grid = ['Grid', properties, ...items];
  const window = { width: r.between(20, 500) };
  if (r.chance(0.35)) window.height = r.between(20, 300);
  if (r.chance(0.6)) return ['Window', window, grid];
  const around = { align: r.of(ALIGNS), gap: length(r, 10) };
  const beside = ['Label', { text: text(r, true) }];
  if (r.chance(0.3)) return ['Window', window, ['ScrollView', {}, ['Column', around, grid, beside]]];
  return ['Window', window, [r.of(['Column', 'Row']), around, grid, beside]];
}

export function generate(seed, index) {
  const r = random(Math.imul(seed, 0x9e3779b1) + index);
  if (r.chance(0.2)) return line(r);
  if (r.chance(0.3)) return form(r);
  const content = node(r, 0, { nodes: 30 });
  // A host may give any size; a Window is not smaller than its content allows.
  if (r.chance(0.25)) return ['Root', { width: r.between(0, 400), height: r.between(0, 400) }, content];
  const window = {};
  if (r.chance(0.75)) window.width = r.between(20, 400);
  if (r.chance(0.4)) window.height = r.between(20, 400);
  return ['Window', window, content];
}

// ------------------------------------------------------------- shrinking ----

/** How much there is to a tree; every step of shrinking lowers it. */
function weight([, properties, ...children]) {
  let sum = 1000;
  for (const value of Object.values(properties)) {
    sum += 100;
    if (typeof value === 'number') sum += value === Math.round(value) ? Math.min(value, 90) / 10 : 20;
    if (typeof value === 'string') sum += value.length;
    if (Array.isArray(value)) sum += value.reduce((a, b) => a + (b ? 10 + b / 10 : 0), 0);
  }
  return children.reduce((total, child) => total + weight(child), sum);
}

/** Trees that are one step simpler. */
function* simpler([kind, properties, ...children]) {
  // The top of a tree has to stay, and a Root keeps its size and its child.
  const isTop = kind === 'Window' || kind === 'Root';
  if (!isTop) {
    // One of the children in place of the node, or what is on a page.
    for (const child of children) yield* kind === 'Tabs' ? child.slice(2) : [child];
    if (kind === 'ScrollView') {
      yield ['Column', omit(properties, 'axis'), ...children];
    } else if (kind === 'Grid') {
      yield ['Column', omit(properties, 'columns'), ...children];
    } else if (kind !== 'Column' && kind !== 'Row') {
      if (kind !== 'Label') yield ['Label', omit(properties, 'text', 'data', 'options')];
      yield ['Column', omit(properties, 'text', 'wrap', 'data', 'options')];
    }
  }
  if (kind !== 'Root') {
    for (let i = 0; i < children.length; i++) {
      yield [kind, properties, ...children.slice(0, i), ...children.slice(i + 1)];
    }
    for (const name of Object.keys(properties)) yield [kind, omit(properties, name), ...children];
  }
  for (const [name, value] of Object.entries(properties)) {
    for (const less of smaller(name, value)) yield [kind, { ...properties, [name]: less }, ...children];
  }
  for (let i = 0; i < children.length; i++) {
    for (const child of simpler(children[i])) {
      yield [kind, properties, ...children.slice(0, i), child, ...children.slice(i + 1)];
    }
  }
}

const omit = (properties, ...names) =>
  Object.fromEntries(Object.entries(properties).filter(([name]) => !names.includes(name)));

function* smaller(name, value) {
  if (typeof value === 'number') {
    yield* [0, 1, 8, 10, 50, 100, Math.round(value / 2), Math.floor(value / 10) * 10, value - 1];
  } else if (name === 'text') {
    const words = value.split(' ');
    if (words.length > 1) {
      yield words.slice(1).join(' ');
      yield words.slice(0, -1).join(' ');
    }
    yield value.slice(1);
    yield value.slice(0, -1);
    yield value.replace('\n', ' ');
    yield value.replace(/[b-j]/, 'a');
  } else if (Array.isArray(value)) {
    for (let i = 0; i < 4; i++) {
      for (const side of [0, Math.floor(value[i] / 2), value[i] - 1]) {
        yield value.map((old, j) => (i === j ? side : old));
      }
    }
  }
}

/**
 * The smallest tree found that still differs, or still is what `wanted` finds.
 * `differences` says for each of some trees what differs, or null.
 */
export function shrink(tree, wanted = violation, differences = compare) {
  let size = weight(tree);
  search: for (;;) {
    const candidates = [];
    for (const candidate of simpler(tree)) {
      const less = weight(candidate);
      const valid = less < size && numbersAreValid(candidate);
      if (valid) candidates.push([candidate, less]);
    }
    for (let at = 0; at < candidates.length; at += 50) {
      const batch = candidates.slice(at, at + 50);
      const found = differences(batch.map(([candidate]) => candidate))
        .findIndex((difference, i) => difference && wanted(batch[i][0]));
      if (found >= 0) {
        [tree, size] = batch[found];
        continue search;
      }
    }
    return tree;
  }
}

const numbersAreValid = ([kind, properties, ...children]) =>
  Object.values(properties).every((value) =>
    (Array.isArray(value) ? value : [value]).every((v) => typeof v !== 'number' || v >= 0)) &&
  ['columns', 'column_span'].every((name) => (properties[name] ?? 1) >= 1) &&
  children.every(numbersAreValid) &&
  children.every(([child]) => child !== 'Window' && child !== 'Root' && (child === 'Tab') === (kind === 'Tabs'));

// ------------------------------------------------------------ exclusions ----

// Steps of the lengths that leave no threshold where it was, both exact in the
// 1/64 px of Chromium.
const NUDGES = [0.125, 0.25];
const LENGTHS = ['width', 'height', 'min_width', 'min_height', 'max_width', 'max_height', 'gap'];

/**
 * The tree with every length a little larger, the sizes of its area included.
 * Not every node by the same, so that no proportion stays as it was.
 */
function nudged([kind, properties, ...children], [width, height], by) {
  let count = 0;
  const move = ([kind, properties, ...children]) => {
    const more = by * (1 + (count++ % 3));
    const moved = { ...properties };
    for (const name of LENGTHS) if (name in moved) moved[name] += more;
    if (moved.padding) moved.padding = moved.padding.map((side) => side + more);
    return [kind, moved, ...children.map(move)];
  };
  return [kind, { ...properties, width: width + by, height: height + by }, ...children.map(move)];
}

/**
 * Whether a difference is the one section 5 leaves open: a size that rounding
 * puts on one side of a threshold or the other. It is gone when every length is
 * a little larger, which a difference in the rules of the two is not.
 */
export function isRounding(tree, difference) {
  const [, , width, height] = difference.core[0];
  return compare(NUDGES.map((by) => nudged(tree, [width, height], by))).every((left) => left === null);
}

/** The difference of a tree that section 5 does not allow, or null. */
function violation(tree) {
  const [difference] = compare([tree]);
  return difference && !isRounding(tree, difference) ? difference : null;
}

/**
 * Compares `count` trees of a seed. Returns how many differ, in all and by
 * rounding only, and the smallest ones of the first `report` of each,
 * described.
 */
export function run(seed, count, report) {
  const differing = [];
  const rounding = [];
  for (let from = 0; from < count; from += 100) {
    const trees = [];
    for (let index = from; index < Math.min(from + 100, count); index++) trees.push(generate(seed, index));
    compare(trees).forEach((difference, i) => {
      if (!difference) return;
      (isRounding(trees[i], difference) ? rounding : differing).push(trees[i]);
    });
  }
  const smallest = (list, wanted) =>
    list
      .slice(0, report)
      .map((tree) => shrink(tree, wanted))
      .sort((a, b) => weight(a) - weight(b))
      .map((tree) => describe(tree, compare([tree])[0]));
  return {
    differ: differing.length,
    rounding: rounding.length,
    smallest: smallest(differing, violation),
    smallestRounding: smallest(rounding, (tree) => {
      const [difference] = compare([tree]);
      return isRounding(tree, difference);
    }),
  };
}

// ---------------------------------------------------------------- resizes ----

/**
 * Sizes to give a tree before its first one again: wide, any, and then the
 * smallest, so that the way back is one to a greater width.
 */
function sizes(seed, index) {
  const r = random(Math.imul(seed, 0x2545f491) + index);
  return [1000, 1000, r.between(0, 400), r.between(0, 400), 0, 0];
}

/**
 * What differs in a tree once it has other sizes and then its first one again,
 * or null.
 */
function resized(tree, others) {
  const frames = core_resized(tree, Float64Array.from(others));
  const length = frames.length / 3;
  const frame = (from) => {
    const values = [...frames.subarray(from, from + 4)];
    return Number.isNaN(values[0]) ? null : values;
  };
  const layout = (start) => {
    const list = [];
    for (let at = start; at < start + length - 2; at += 4) list.push(frame(at));
    // A Root has no node for its area.
    if (tree[0] === 'Root') list.unshift([0, 0, tree[1].width, tree[1].height]);
    list.push([...frames.subarray(start + length - 2, start + length)]);
    return list;
  };
  // Right after the way back, and after the same size once more.
  for (const start of [length, 2 * length]) {
    const differs = frames.subarray(0, length).some((value, i) => !Object.is(value, frames[start + i]));
    if (differs) return { core: layout(0), chromium: layout(start) };
  }
  return null;
}

/**
 * Lays out `count` trees of a seed, gives each other sizes and then its first
 * one again. Returns how many differ from their first layout then, and the
 * smallest ones of the first `report`, described.
 */
export function runResized(seed, count, report) {
  const differing = [];
  for (let index = 0; index < count; index++) {
    const tree = generate(seed, index);
    const others = sizes(seed, index);
    if (resized(tree, others)) differing.push({ tree, others });
  }
  const smallest = differing.slice(0, report).map(({ tree, others }) => {
    const of = (trees) => trees.map((tree) => resized(tree, others));
    const small = shrink(tree, () => true, of);
    return `sizes ${others}: ${describe(small, resized(small, others), ['first', 'then'])}`;
  });
  return { differ: differing.length, smallest };
}

// ------------------------------------------------------- the web backend ----

/**
 * The tree with empty Columns in place of the leaves whose sizes the platform
 * decides. That of an Image follows from its file.
 */
function containersOnly([kind, properties, ...children]) {
  if (['Window', 'Column', 'Row', 'Grid', 'ScrollView', 'Tabs', 'Tab'].includes(kind)) return [kind, properties, ...children.map(containersOnly)];
  if (kind === 'Image') return [kind, properties];
  const { text, wrap, options, control_padding, control_border, ...item } = properties;
  const [min_width, min_height] = controlSize(kind, properties) ?? [(text ?? '').length, 16];
  return ['Column', { min_width, min_height, ...item }];
}

/** The tree with a file for each Image in place of the size of its picture. */
async function withFiles([kind, properties, ...children]) {
  const own = { ...properties };
  if (own.data) {
    const canvas = new OffscreenCanvas(...own.data);
    canvas.getContext('2d');
    own.data = new Uint8Array(await (await canvas.convertToBlob()).arrayBuffer());
  }
  return [kind, own, ...await Promise.all(children.map(withFiles))];
}

// The row of tabs of the web backend with the sizes of the headless one.
const TABS = document.createElement('style');
TABS.textContent = `.nv-tabs > .nv-tab-row > div { height: ${px(TAB_ROW)}; }
  .nv-tabs > .nv-tab-row button { padding: 0 8px; ${FONT} }
  .nv-tabs > .nv-pages { border-width: 0 ${px(TABS_FRAME)} ${px(TABS_FRAME)}; }`;

const isSideways = ([kind, { axis }, ...children]) =>
  (kind === 'ScrollView' && axis === 'horizontal') || children.some(isSideways);

/** For each node in the order of the tree, whether it is on a page of Tabs that is not shown. */
function onHiddenPage([kind, , ...children], isHidden = false) {
  const shown = children.findIndex(([, { visible = true }]) => visible);
  const below = children.map((child, i) => onHiddenPage(child, isHidden || (kind === 'Tabs' && i !== shown)));
  return [isHidden, ...below.flat()];
}

/**
 * Lays out the containers of random trees with the web backend itself, in an
 * element of the size the core chooses. Returns how many were compared, and the
 * first tree that differs, described.
 */
export async function runWeb(seed, count) {
  const cases = [];
  for (let index = 0; cases.length < count; index++) {
    const tree = generate(seed, index);
    if (tree[0] !== 'Window') continue;
    const containers = containersOnly(tree);
    const core = [...core_layout(containers)];
    const element = document.body.appendChild(document.createElement('div'));
    element.style.cssText = `position:absolute;left:0;top:0;width:${px(core[2])};height:${px(core[3])}`;
    const app = new Fixture(element);
    element.firstElementChild.shadowRoot.append(BAR.cloneNode(true), TABS.cloneNode(true));
    const nodes = [];
    const build = ([kind, properties, ...children]) => {
      const node = app.create(kind);
      nodes.push(node);
      for (const [name, value] of Object.entries(properties)) app.set(node, name, value);
      for (const child of children) app.append(node, build(child));
      return node;
    };
    build(await withFiles(containers));
    cases.push({ tree: containers, core, element, app, nodes });
  }
  await new Promise((resolve) => setTimeout(resolve));
  let failed = null;
  for (const { tree, core, element, app, nodes } of cases) {
    // The Window is the element of the page.
    const theirs = nodes.map((node, i) => (i === 0 ? core.slice(0, 4) : [...app.observe(node)].slice(0, 4)));
    const isHidden = onHiddenPage(tree);
    const ours = nodes.map((_, i) => (isHidden[i] ? [] : core.slice(i * 4, i * 4 + 4)));
    const frame = (values) => (values.length === 0 || Number.isNaN(values[0]) ? null : values);
    const difference = { core: ours.map(frame), chromium: theirs.map(frame) };
    const differs = difference.core.some((a, i) => !same(a, difference.chromium[i]));
    app.unmount();
    element.remove();
    if (differs) {
      failed ??= describe(tree, { core: [...difference.core, null], chromium: [...difference.chromium, null] });
    }
  }
  const sideways = cases.filter(({ tree }) => isSideways(tree)).length;
  return { compared: cases.length, sideways, failed };
}
