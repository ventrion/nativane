// The rating in a browser: a custom element with a canvas.

// snippet: control
class OwnStars extends HTMLElement {
  static observedAttributes = ['value', 'aria-disabled'];

  #canvas = document.createElement('canvas');
  #dark = matchMedia('(prefers-color-scheme: dark)');
  // Told once when it gets a place in the page: before that it has no colours.
  #placed = new ResizeObserver(() => this.#draw());
  #changes;

  constructor() {
    super();
    const style = document.createElement('style');
    style.textContent = `
      :host { display: block; width: 136px; height: 24px; color: AccentColor; }
      :host([aria-disabled="true"]) { color: GrayText; }
      :host(:focus) { outline: none; }
      :host(:focus-visible) { outline: 2px solid; outline-offset: 3px; border-radius: 4px; }
      canvas { display: block; width: 136px; height: 24px; }`;
    this.attachShadow({ mode: 'open' }).append(style, this.#canvas);
    this.addEventListener('pointerdown', (event) => {
      if (event.button === 0) this.#choose(Math.floor(event.offsetX / 28) + 1);
    });
    this.addEventListener('keydown', (event) => {
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      const wanted = {
        ArrowLeft: this.value - 1, ArrowDown: this.value - 1,
        ArrowRight: this.value + 1, ArrowUp: this.value + 1,
        Home: 0, End: 5, 0: 0, 1: 1, 2: 2, 3: 3, 4: 4, 5: 5,
      }[event.key];
      // Tab and the shortcuts are for others.
      if (wanted === undefined) return;
      event.preventDefault();
      this.#choose(wanted);
    });
  }

  get value() {
    return Number(this.getAttribute('value'));
  }

  // The user wants this value.
  #choose(wanted) {
    const value = Math.min(Math.max(wanted, 0), 5);
    if (value === this.value) return;
    this.setAttribute('value', value);
    this.onChange(value);
  }

  connectedCallback() {
    this.tabIndex = 0;
    this.role = 'slider';
    this.ariaValueMin = 0;
    this.ariaValueMax = 5;
    this.#changes = new AbortController();
    const { signal } = this.#changes;
    this.#dark.addEventListener('change', () => this.#draw(), { signal });
    // Also when the user zooms, or takes the window to another screen.
    window.addEventListener('resize', () => this.#draw(), { signal });
    this.#placed.observe(this);
  }

  disconnectedCallback() {
    this.#changes.abort();
    this.#placed.disconnect();
  }

  attributeChangedCallback() {
    this.ariaValueNow = this.value;
    this.ariaValueText = `${this.value} of 5`;
    this.#draw();
  }
  // end: control

  // snippet: drawing
  // Draws five stars of 24 by 24, 28 from one to the next, in pixels of CSS. A canvas has
  // pixels of its own: it needs as many as the screen has there.
  #draw() {
    const scale = window.devicePixelRatio;
    this.#canvas.width = Math.round(136 * scale);
    this.#canvas.height = Math.round(24 * scale);
    const context = this.#canvas.getContext('2d');
    context.scale(scale, scale);
    // What the style above says, as it is now: a canvas does not follow it.
    const { color } = getComputedStyle(this);
    context.fillStyle = color;
    context.strokeStyle = color;
    context.lineWidth = 1.5;
    context.lineJoin = 'round';
    for (let star = 0; star < 5; star += 1) {
      context.beginPath();
      for (let corner = 0; corner < 10; corner += 1) {
        // The first one is at the top, and each second one further inside.
        const angle = ((corner * 36 - 90) * Math.PI) / 180;
        const radius = corner % 2 === 0 ? 10.5 : 4.8;
        context.lineTo(
          28 * star + 12 + radius * Math.cos(angle),
          12.6 + radius * Math.sin(angle),
        );
      }
      context.closePath();
      if (star < this.value) context.fill();
      context.stroke();
    }
  }
  // end: drawing
}

customElements.define('own-stars', OwnStars);

export function makeStars(name, onChange) {
  const stars = document.createElement('own-stars');
  stars.ariaLabel = name;
  stars.onChange = onChange;
  return stars;
}
