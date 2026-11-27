// Image centrale : recadrage carré et réduction à 512×512 avant l'envoi à l'app.
// La photo d'origine n'est jamais gardée en mémoire (une photo 4000×4000 décodée pèse 64 Mo).

export const LOGO_SIZE = 512;

/** Carré centré pris sur le plus petit côté. */
export function coverCrop(w: number, h: number): { sx: number; sy: number; side: number } {
  const side = Math.min(w, h);
  return { sx: Math.round((w - side) / 2), sy: Math.round((h - side) / 2), side };
}

/** Fichier choisi (PNG, JPEG, WebP) → PNG 512×512. */
export async function toLogoPng(file: File): Promise<Uint8Array> {
  let source: ImageBitmap;
  try {
    source = await createImageBitmap(file);
  } catch {
    throw new Error("image illisible");
  }
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = LOGO_SIZE;
  try {
    const { sx, sy, side } = coverCrop(source.width, source.height);
    const ctx = canvas.getContext("2d")!;
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(source, sx, sy, side, side, 0, 0, LOGO_SIZE, LOGO_SIZE);
  } finally {
    source.close();
  }
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  canvas.width = canvas.height = 0;
  if (!blob) throw new Error("image illisible");
  return new Uint8Array(await blob.arrayBuffer());
}
