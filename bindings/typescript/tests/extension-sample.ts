// What the library of the extension has for tests, `nativane_extension_test_test_*`.

import koffi from "koffi";

export class Sample {
  readonly #library = koffi.load(process.env["NATIVANE_EXTENSION_TEST_LIBRARY"]!);
  /** What the library may call until the next `new`. */
  #kept: bigint | undefined;

  #function(name: string, result: string, ...parameters: string[]) {
    return this.#library.func(`nativane_extension_test_test_${name}`, result, parameters);
  }

  readonly #begin = this.#function("begin", "void", "double", "int32_t");
  readonly #heard = this.#function("heard", "str");
  readonly #onHeard = this.#function("on_heard", "void", "void *", "void *");
  readonly #whenHeard = this.#function("when_heard", "void", "double", "int32_t");

  readonly count: () => number = this.#function("count", "int32_t");
  readonly step: (by: number) => void = this.#function("step", "void", "double");
  readonly idle: () => void = this.#function("idle", "void");
  readonly ask: () => void = this.#function("ask", "void");
  readonly level: (level: number) => void = this.#function("level", "void", "double");
  readonly freedWithin: () => number = this.#function("freed_within", "int32_t");
  readonly amount: () => number = this.#function("amount", "double");
  readonly lead: (to: number) => void = this.#function("lead", "void", "double");
  readonly keepWith: (status: number) => void = this.#function("keep_with", "void", "int32_t");
  readonly calls: () => number = this.#function("calls", "int32_t");
  readonly given: () => number = this.#function("given", "int32_t");
  readonly tellTone: (tone: number) => void = this.#function("tell_tone", "void", "int32_t");
  readonly tellOnFree: () => void = this.#function("tell_on_free", "void");
  readonly tellLate: (amount: number) => void = this.#function("tell_late", "void", "double");
  readonly tellElsewhere: (amount: number) => void =
    this.#function("tell_elsewhere", "void", "double");
  readonly wraps: () => number = this.#function("wraps", "int32_t");
  readonly unit: () => string = this.#function("unit", "str");
  readonly tone: () => number = this.#function("tone", "int32_t");
  readonly #showSomething = this.#function("show_something", "void", "int32_t");
  readonly #toldElsewhere = this.#function("told_elsewhere", "int32_t");
  readonly #numbers = this.#function("numbers", "size_t", "void *");
  readonly #text = this.#function("text", "str");

  /** The next `new` finds out this number, or fails. */
  begin(amount: number, fails: boolean): void {
    this.#begin(amount, Number(fails));
  }

  /** What it has learned to be handled. */
  heard(): string {
    return this.#heard();
  }

  /** Has the last instance do this whenever it learns of that. */
  onHeard(action: () => unknown): void {
    if (this.#kept !== undefined) koffi.unregister(this.#kept);
    const type = koffi.pointer(koffi.proto("int32_t", ["void *"]));
    this.#kept = koffi.register(() => {
      action();
      return 0;
    }, type);
    this.#onHeard(this.#kept, 0n);
  }

  whenHeard(step: number, refuses: boolean): void {
    this.#whenHeard(step, Number(refuses));
  }

  showSomething(isThere: boolean): void {
    this.#showSomething(Number(isThere));
  }

  toldElsewhere(): boolean {
    return this.#toldElsewhere() !== 0;
  }

  /** The drawing that the last instance has. */
  shown(): { numbers: number[]; text: string } {
    const first = new BigUint64Array(1);
    const count = Number(this.#numbers(first));
    return { numbers: Array.from(koffi.decode(first[0], "double", count)), text: this.#text() };
  }
}
