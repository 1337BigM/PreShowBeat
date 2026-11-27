// Image centrale : chargée une fois par révision depuis `/user/logo`, décodée en bitmap.

export class LogoImage {
  private rev = 0;
  private current: ImageBitmap | null = null;

  /** Recharge l'image si la révision change ; 0 (ou une erreur) = pas d'image. */
  update(rev: number): void {
    if (rev === this.rev) return;
    this.rev = rev;
    this.replace(null);
    if (rev === 0) return;
    fetch(`/user/logo?v=${rev}`)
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
