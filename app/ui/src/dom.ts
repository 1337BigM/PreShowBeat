// Écritures dans la page seulement quand une valeur change (J5) : chaque écriture relance
// le style, la mise en page et le dessin de WebView2, même pour une valeur identique.

/** Ce dont `DomWriter` a besoin d'un élément (un `HTMLElement` convient). */
export interface Writable {
  textContent: string | null;
  className: string;
  style: { setProperty(name: string, value: string): void };
}

export class DomWriter {
  private readonly last = new WeakMap<Writable, Map<string, string>>();

  text(el: Writable, value: string): void {
    if (this.changed(el, "#text", value)) el.textContent = value;
  }

  cls(el: Writable, value: string): void {
    if (this.changed(el, "#class", value)) el.className = value;
  }

  style(el: Writable, prop: string, value: string): void {
    if (this.changed(el, prop, value)) el.style.setProperty(prop, value);
  }

  private changed(el: Writable, key: string, value: string): boolean {
    let m = this.last.get(el);
    if (!m) {
      m = new Map();
      this.last.set(el, m);
    }
    if (m.get(key) === value) return false;
    m.set(key, value);
    return true;
  }
}

/** Arrondi à `1/steps` : une variation invisible à l'écran ne produit aucune écriture. */
export function quantize(v: number, steps: number): number {
  return Math.round(v * steps) / steps;
}
