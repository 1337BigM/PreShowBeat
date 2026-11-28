// Image centrale : chargée une fois par révision depuis `/user/logo`, décodée en bitmap.

export class LogoImage {
  private rev = 0;
  private current: ImageBitmap | null = null;

  private readonly base: string;

  /** `base` : origine du serveur ("" = la page est servie par lui, cas d'OBS). */
  constructor(base = "") {
    this.base = base;
  }

  /** Recharge l'image si la révision change ; 0 (ou une erreur) = pas d'image. */
  update(rev: number): void {
    if (rev === this.rev) return;
    this.rev = rev;
    this.replace(null);
    if (rev === 0) return;
    fetch(`${this.base}/user/logo?v=${rev}`)
      .then((r) => (r.ok ? r.blob() : null))
      .then((b) => (b ? createImageBitmap(b) : null))
      .then((bmp) => {
        // Une révision plus récente a pu arriver entre-temps.
        if (rev === this.rev) this.replace(bmp);
        else bmp?.close();
      })
      .catch(() => {
        if (rev === this.rev) this.replace(null);
      });
  }

  bitmap(): ImageBitmap | null {
    return this.current;
  }

  private replace(bmp: ImageBitmap | null): void {
    this.current?.close();
    this.current = bmp;
  }
}
