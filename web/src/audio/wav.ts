/**
 * WAV export from interleaved stereo float.
 * 24-bit and 16-bit are TPDF-dithered at their LSB; 32-bit float is written as is.
 */

export type WavFormat = 'pcm24' | 'pcm16' | 'float32';

export const WAV_FORMATS: { id: WavFormat; label: string }[] = [
  { id: 'pcm24', label: 'WAV 24-bit' },
  { id: 'pcm16', label: 'WAV 16-bit (dithered)' },
  { id: 'float32', label: 'WAV 32-bit float' },
];

export function encodeWav(interleaved: Float32Array, sampleRate: number, format: WavFormat): Blob {
  const channels = 2;
  const bytes = format === 'pcm16' ? 2 : format === 'pcm24' ? 3 : 4;
  const dataLen = interleaved.length * bytes;
  const buf = new ArrayBuffer(44 + dataLen);
  const v = new DataView(buf);
  const ascii = (o: number, s: string) => [...s].forEach((c, i) => v.setUint8(o + i, c.charCodeAt(0)));
  ascii(0, 'RIFF');
  v.setUint32(4, 36 + dataLen, true);
  ascii(8, 'WAVE');
  ascii(12, 'fmt ');
  v.setUint32(16, 16, true);
  v.setUint16(20, format === 'float32' ? 3 : 1, true);
  v.setUint16(22, channels, true);
  v.setUint32(24, sampleRate, true);
  v.setUint32(28, sampleRate * channels * bytes, true);
  v.setUint16(32, channels * bytes, true);
  v.setUint16(34, bytes * 8, true);
  ascii(36, 'data');
  v.setUint32(40, dataLen, true);

  let o = 44;
  if (format === 'float32') {
    for (let i = 0; i < interleaved.length; i++, o += 4) v.setFloat32(o, interleaved[i], true);
    return new Blob([buf], { type: 'audio/wav' });
  }
  const full = format === 'pcm16' ? 32767 : 8388607;
  for (let i = 0; i < interleaved.length; i++, o += bytes) {
    const dither = Math.random() - Math.random(); // TPDF, ±1 LSB
    const q = Math.max(-full - 1, Math.min(full, Math.round(interleaved[i] * full + dither)));
    if (bytes === 2) v.setInt16(o, q, true);
    else {
      v.setUint8(o, q & 0xff);
      v.setUint8(o + 1, (q >> 8) & 0xff);
      v.setUint8(o + 2, (q >> 16) & 0xff);
    }
  }
  return new Blob([buf], { type: 'audio/wav' });
}

export function download(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
