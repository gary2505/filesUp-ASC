// Ink-profile analyzer for PNGs: prints horizontal ink runs (column boundaries)
// and vertical content span. Usage: node ink-profile.js <png> [yFrom] [yTo]
const fs = require('fs');
const zlib = require('zlib');

function decodePng(buf) {
  if (buf.readUInt32BE(0) !== 0x89504e47) throw new Error('not a PNG');
  let pos = 8, width = 0, height = 0, bitDepth = 0, colorType = 0;
  const idat = [];
  const plte = [];
  while (pos < buf.length) {
    const len = buf.readUInt32BE(pos);
    const type = buf.toString('ascii', pos + 4, pos + 8);
    const data = buf.subarray(pos + 8, pos + 8 + len);
    if (type === 'IHDR') {
      width = data.readUInt32BE(0); height = data.readUInt32BE(4);
      bitDepth = data[8]; colorType = data[9];
    } else if (type === 'IDAT') idat.push(data);
    else if (type === 'PLTE') plte.push(data);
    else if (type === 'IEND') break;
    pos += 12 + len;
  }
  if (bitDepth !== 8) throw new Error('unsupported bit depth ' + bitDepth);
  const channels = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 }[colorType];
  const palette = colorType === 3 ? Buffer.concat(plte) : null;
  const raw = zlib.inflateSync(Buffer.concat(idat));
  const stride = width * channels;
  const out = Buffer.alloc(width * height * channels);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const row = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    const prev = y > 0 ? out.subarray((y - 1) * stride, y * stride) : null;
    const cur = out.subarray(y * stride, (y + 1) * stride);
    for (let i = 0; i < stride; i++) {
      const a = i >= channels ? cur[i - channels] : 0;
      const b = prev ? prev[i] : 0;
      const c = i >= channels && prev ? prev[i - channels] : 0;
      let v = row[i];
      if (filter === 1) v = (v + a) & 0xff;
      else if (filter === 2) v = (v + b) & 0xff;
      else if (filter === 3) v = (v + ((a + b) >> 1)) & 0xff;
      else if (filter === 4) {
        const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
        v = (v + (pa <= pb && pa <= pc ? a : pb <= pc ? b : c)) & 0xff;
      }
      cur[i] = v;
    }
  }
  return { width, height, channels, data: out, palette };
}

const [path, yFrom = 0.25, yTo = 0.9] = process.argv.slice(2);
const { width, height, channels, data, palette } = decodePng(fs.readFileSync(path));
console.log(`size: ${width}x${height} channels=${channels}${palette ? ' palette' : ''}`);
const lum = (x, y) => {
  const o = (y * width + x) * channels;
  if (palette) {
    const p = data[o] * 3;
    return palette[p] + palette[p + 1] + palette[p + 2];
  }
  let sum = 0;
  for (let c = 0; c < Math.min(channels, 3); c++) sum += data[o + c];
  return sum;
};
const y0 = Math.floor(height * yFrom), y1 = Math.floor(height * yTo);
const colInk = new Uint32Array(width);
for (let y = y0; y < y1; y++) {
  for (let x = 0; x < width; x++) {
    if (lum(x, y) < 380) colInk[x]++;
  }
}
const runs = [];
let inRun = false, start = 0;
for (let x = 0; x < width; x++) {
  if (colInk[x] > 0 && !inRun) { start = x; inRun = true; }
  else if (colInk[x] === 0 && inRun) {
    if (x - start > 3) runs.push([start, x - 1]);
    inRun = false;
  }
}
console.log('ink runs (x ranges):');
for (const [a, b] of runs) console.log(`  ${a} - ${b}  width=${b - a + 1}`);
// per-slice runs: split the page into 12 horizontal slices, show x runs of each
const SLICES = 12;
for (let s = 0; s < SLICES; s++) {
  const sy0 = Math.floor((height * (s + 0.35)) / (SLICES + 0.35 * SLICES));
  const sy1 = Math.floor((height * (s + 1.35)) / (SLICES + 0.35 * SLICES));
  const ink = new Uint32Array(width);
  for (let y = sy0; y < sy1; y++) for (let x = 0; x < width; x++) if (lum(x, y) < 380) ink[x]++;
  const rr = [];
  let ir = false, st = 0;
  for (let x = 0; x < width; x++) {
    if (ink[x] > 0 && !ir) { st = x; ir = true; }
    else if (ink[x] === 0 && ir) { if (x - st > 3) rr.push(`${st}-${x - 1}`); ir = false; }
  }
  console.log(`slice y ${sy0}-${sy1}: ${rr.join('  ') || '(empty)'}`);
}
const rowInk = new Uint32Array(height);
for (let y = 0; y < height; y++) {
  for (let x = 0; x < width; x++) {
    if (lum(x, y) < 380) rowInk[y]++;
  }
}
let first = -1, last = -1;
for (let y = 0; y < height; y++) if (rowInk[y] > 0) { if (first < 0) first = y; last = y; }
console.log(`content rows span: ${first} .. ${last} of ${height}`);
