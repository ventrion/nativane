// The custom element of the example `dots`.
class DotField extends HTMLElement {
  static observedAttributes = ['dots'];

  #canvas = document.createElement('canvas');
  #resized = new ResizeObserver(() => this.#draw());

  constructor() {
    super();
    const style = document.createElement('style');
    style.textContent = `
      :host { display: block; overflow: hidden; outline: 1px solid gray; }
      :host(:focus) { outline: 2px solid Highlight; }
      canvas { display: block; position: absolute; }`;
    this.attachShadow({ mode: 'open' }).append(style, this.#canvas);
    const add = () => this.setAttribute('dots', this.add());
    this.addEventListener('click', add);
    this.addEventListener('keydown', (event) => {
      if (event.key !== ' ') return;
      event.preventDefault();
      add();
    });
  }

  connectedCallback() {
    this.tabIndex = 0;
    this.#resized.observe(this);
  }

  disconnectedCallback() {
    this.#resized.disconnect();
  }

  attributeChangedCallback() {
    this.#draw();
  }

  #draw() {
    const [width, height] = [this.clientWidth, this.clientHeight];
    const scale = window.devicePixelRatio;
    this.#canvas.width = width * scale;
    this.#canvas.height = height * scale;
    this.#canvas.style.width = `${width}px`;
    this.#canvas.style.height = `${height}px`;
    const context = this.#canvas.getContext('2d');
    context.scale(scale, scale);
    context.fillStyle = getComputedStyle(this).color;
    const columns = Math.max(1, Math.floor(width / 20) - 1);
    for (let dot = 0; dot < Number(this.getAttribute('dots')); dot += 1) {
      const [x, y] = [dot % columns, Math.floor(dot / columns)];
      context.beginPath();
      context.arc(20 * x + 20, 20 * y + 20, 6, 0, 2 * Math.PI);
      context.fill();
    }
  }
}

customElements.define('dot-field', DotField);

export function makeField(add) {
  const field = document.createElement('dot-field');
  field.add = add;
  return field;
}
