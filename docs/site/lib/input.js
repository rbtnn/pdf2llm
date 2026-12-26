/** File dispatch shared by the browser and Node. Editable PNGs are images with optional XML. */
const extension = /\.(drawio(?:\.(?:xml|svg|png))?|pdf|png|jpe?g)$/i;

export function inputKind(name, mime = '') {
  const ext = name.match(extension)?.[1].toLowerCase();
  if (ext === 'pdf') return 'pdf';
  if (ext === 'drawio.png') return 'image';
  if (ext?.startsWith('drawio')) return 'drawio';
  if (ext || /^image\/(?:png|jpeg)$/i.test(mime)) return 'image';
  return mime === 'application/pdf' ? 'pdf' : null;
}

export const outputStem = name => name.replace(extension, '');

export async function decodePicture(bytes, createCanvas, load) {
  const data = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const png = data.length >= 8 && [137,80,78,71,13,10,26,10].every((b,i) => data[i] === b);
  const jpeg = data[0] === 255 && data[1] === 216 && data[2] === 255;
  if (!png && !jpeg) throw Error('PNG / JPEG 画像ではありません');
  const image = await load(data, png ? 'image/png' : 'image/jpeg');
  try {
    const { width, height } = image;
    if (!width || !height || width*height > 40_000_000) throw Error('画像サイズが不正か、4000万画素を超えています');
    const canvas = createCanvas(width, height);
    const ctx = canvas.getContext('2d');
    // Tesseract and the diagram detector must see the same opaque background.
    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, width, height);
    ctx.drawImage(image, 0, 0);
    return canvas;
  } finally {
    image.close?.();
  }
}
