import { describe, expect, it } from 'vitest';
import { encodeWav } from '../audio/wav';

const bytes = async (b: Blob) => new DataView(await b.arrayBuffer());

describe('WAV export', () => {
  const pcm = new Float32Array([0.5, -0.5, 0, 1, -1, 0.25]);

  it('writes a valid 24-bit header and dithered samples', async () => {
    const v = await bytes(encodeWav(pcm, 48000, 'pcm24'));
    expect(v.byteLength).toBe(44 + pcm.length * 3);
    expect(v.getUint16(20, true)).toBe(1);
    expect(v.getUint16(22, true)).toBe(2);
    expect(v.getUint32(24, true)).toBe(48000);
    expect(v.getUint16(34, true)).toBe(24);
    const s0 = v.getUint8(44) | (v.getUint8(45) << 8) | (v.getInt8(46) << 16);
    expect(Math.abs(s0 - 0.5 * 8388607)).toBeLessThanOrEqual(2);
  });

  it('writes 16-bit with full-scale clamping', async () => {
    const v = await bytes(encodeWav(pcm, 44100, 'pcm16'));
    expect(v.getUint16(34, true)).toBe(16);
    expect(v.getInt16(44 + 3 * 2, true)).toBeGreaterThanOrEqual(32765);
    expect(v.getInt16(44 + 4 * 2, true)).toBeLessThanOrEqual(-32766);
  });

  it('writes 32-bit float losslessly', async () => {
    const v = await bytes(encodeWav(pcm, 44100, 'float32'));
    expect(v.getUint16(20, true)).toBe(3);
    expect(v.getFloat32(44 + 5 * 4, true)).toBe(0.25);
  });
});
