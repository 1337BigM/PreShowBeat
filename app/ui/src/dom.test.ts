import { test } from "node:test";
import assert from "node:assert/strict";
import { DomWriter, quantize, type Writable } from "./dom.ts";

/** Faux élément qui compte les écritures. */
function fake(): Writable & { writes: number } {
  let text: string | null = "";
  let cls = "";
  const el = {
    writes: 0,
    get textContent() {
      return text;
    },
    set textContent(v: string | null) {
      el.writes++;
      text = v;
    },
    get className() {
      return cls;
    },
    set className(v: string) {
      el.writes++;
      cls = v;
    },
    style: {
      setProperty(_name: string, _value: string) {
        el.writes++;
      },
    },
  };
  return el;
}

test("une même valeur n'est écrite qu'une fois", () => {
  const w = new DomWriter();
  const el = fake();
  for (let i = 0; i < 3; i++) w.text(el, "a");
  assert.equal(el.writes, 1);
  assert.equal(el.textContent, "a");
});

test("une nouvelle valeur est écrite", () => {
  const w = new DomWriter();
  const el = fake();
  w.text(el, "a");
  w.text(el, "b");
  assert.equal(el.writes, 2);
});

test("chaque propriété de style est suivie à part", () => {
  const w = new DomWriter();
  const el = fake();
  for (let i = 0; i < 3; i++) {
    w.style(el, "width", "10%");
    w.style(el, "opacity", "1");
  }
  assert.equal(el.writes, 2);
});

test("texte, classe et style d'un même élément sont indépendants", () => {
  const w = new DomWriter();
  const el = fake();
  w.text(el, "x");
  w.cls(el, "x");
  w.style(el, "opacity", "x");
  w.text(el, "x");
  w.cls(el, "x");
  assert.equal(el.writes, 3);
});

test("quantize regroupe les variations invisibles", () => {
  assert.equal(quantize(0.501, 50), quantize(0.509, 50));
  assert.notEqual(quantize(0.5, 50), quantize(0.54, 50));
  assert.equal(quantize(1, 50), 1);
  assert.equal(quantize(0, 50), 0);
});
