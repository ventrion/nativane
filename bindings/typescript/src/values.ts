// What a property can be given, and how it gets to the library.

import { native } from "./native.ts";

/** A width or height: logical pixels, or `"auto"`. */
export type Length = number | "auto";

/** A distance for all four sides, or one for each. */
export type Insets = number | readonly [top: number, right: number, bottom: number, left: number];

/** A value that the library cannot be given. The message is what would be right. */
export class Refused extends Error {}

/** The type of a property: how a value becomes the arguments of a function of the addon. */
export interface PropertyType<T, A extends unknown[] = unknown[]> {
  /** What it takes, for an error. The addon throws a TypeError for anything else. */
  readonly takes: string;
  /** May throw {@link Refused}, with what the property takes. */
  readonly arguments: (value: T) => A;
  /** Passes the value of a signal on. */
  readonly pass: (out: bigint, ...values: A) => number;
}

/**
 * Refuses a text with half of a character, which cannot be written in UTF-8. Node would put
 * another character in its place, without a word.
 */
function whole(text: string, takes = "a string"): string {
  if (typeof text === "string" && !text.isWellFormed()) {
    throw new Refused(`${takes} without halves of surrogate pairs`);
  }
  return text;
}

/** The text, if this is one that the library takes. */
export function textOf(value: unknown): string {
  if (typeof value !== "string") throw new Refused("a string");
  return whole(value);
}

const one = <T>(value: T): [T] => [value];

export const boolean: PropertyType<boolean, [boolean]> = {
  takes: "a boolean",
  arguments: one,
  pass: native.valueSetBool,
};

export const number: PropertyType<number, [number]> = {
  takes: "a number",
  arguments: one,
  pass: native.valueSetF64,
};

export const string: PropertyType<string, [string]> = {
  takes: "a string",
  arguments: (value) => [whole(value)],
  pass: native.valueSetString,
};

export const strings: PropertyType<readonly string[], [readonly string[]]> = {
  takes: "an array of strings",
  arguments: (value) => {
    if (Array.isArray(value)) value.forEach((text) => whole(text, "an array of strings"));
    return [value];
  },
  pass: native.valueSetStrings,
};

export const bytes: PropertyType<Uint8Array, [Uint8Array]> = {
  takes: "a Uint8Array",
  arguments: one,
  pass: native.valueSetBytes,
};

export const insets: PropertyType<Insets, [number, number, number, number]> = {
  takes: "a number for all sides, or an array of four numbers",
  arguments: (value) =>
    typeof value === "number" ? [value, value, value, value] : [...value],
  pass: native.valueSetInsets,
};

/** `auto` is the number that stands for `"auto"` in the C ABI. */
export const length = (auto: number): PropertyType<Length, [number]> => ({
  takes: 'a number or "auto"',
  arguments: (value) => [value === "auto" ? auto : value],
  pass: native.valueSetLength,
});

/** A value of an enum, with the number that each has in the C ABI. */
export const oneOf = <T extends string>(
  codes: Readonly<Record<T, number>>,
): PropertyType<T, [number]> => {
  const all = new Map<string, number>(Object.entries(codes));
  const names = [...all.keys()].map((name) => `"${name}"`);
  const takes = `${names.slice(0, -1).join(", ")} or ${names.at(-1)}`;
  return {
    takes,
    arguments: (value) => {
      const code = all.get(value);
      if (code === undefined) throw new Refused(takes);
      return [code];
    },
    pass: native.valueSetEnum,
  };
};
