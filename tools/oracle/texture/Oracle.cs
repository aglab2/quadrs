// Oracle: runs the ORIGINAL Quad64 texture codecs (orig/src/Scripts/TextureFormats.cs) on real
// textures from segment 0x02 (MIO0 at ROM 0x108A40, decoded with orig/src/MIO0/libmio0.cs).
//
// Row kinds (first column = key, all numbers hex except WxH and len):
//   tex:<segoff>:<fmt>:<W>x<H>:<len>             decoded_rgba_sha1  encoded_sha1
//       every segment-02 texture listed in orig/data/OtherTextures_NA.json
//   raw:<segoff>:<fmt>:<W>x<H>:<len>:<paloff>    decoded_rgba_sha1  encoded_sha1|-
//       segment bytes reinterpreted in every format (CI palette = 256 BE u16 at <paloff>);
//       len one byte short exercises the "too little data" path (transparent image)
//   cross:<segoff>:<srcfmt>:<W>x<H>:<dstfmt>     encoded_sha1
//       real texture decoded in its own format, then encoded into another format
//
// decoded_rgba_sha1 is the sha1 of the Bitmap as R,G,B,A bytes (row-major, read via LockBits).
// Encoders: CI is unsupported in the original (prints "-"); 0x88 uses encodeI8 and 0x90 uses
// encodeI4, because encodeTexture() dispatches 0x88 to encodeI4 (bug) and 0x90 to 1BPP.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using LIBMIO0;
using Quad64.src.Scripts;

class TextureOracle {
    static TextWriter outw;
    static SHA1 sha = SHA1.Create();

    static string Hash(byte[] d) {
        return BitConverter.ToString(sha.ComputeHash(d)).Replace("-", "").ToLower();
    }

    static byte[] Rgba(Bitmap b) {
        var bd = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        byte[] bgra = new byte[b.Width * b.Height * 4];
        for (int y = 0; y < b.Height; y++)
            Marshal.Copy(bd.Scan0 + y * bd.Stride, bgra, y * b.Width * 4, b.Width * 4);
        b.UnlockBits(bd);
        byte[] rgba = new byte[bgra.Length];
        for (int i = 0; i < bgra.Length; i += 4) {
            rgba[i] = bgra[i + 2]; rgba[i + 1] = bgra[i + 1]; rgba[i + 2] = bgra[i]; rgba[i + 3] = bgra[i + 3];
        }
        return rgba;
    }

    static int Bits(byte fmt) {
        return fmt == 0x90 ? 4 : (fmt == 0x33 ? 1 : TextureFormats.getNumberOfBitsForFormat(fmt));
    }

    static Bitmap Decode(byte fmt, byte[] seg, int off, int len, int w, int h, ushort[] pal) {
        byte[] data = new byte[len];
        Array.Copy(seg, off, data, 0, len);
        return TextureFormats.decodeTexture(fmt, data, w, h, pal, true);
    }

    static string Encode(byte fmt, Bitmap b) {
        switch (fmt) {
            case 0x40: case 0x48: return "-";
            case 0x88: return Hash(TextureFormats.encodeI8(b));
            case 0x90: return Hash(TextureFormats.encodeI4(b));
            default: return Hash(TextureFormats.encodeTexture(fmt, b));
        }
    }

    static void Main(string[] args) {
        outw = Console.Out;
        Console.SetOut(TextWriter.Null);
        byte[] rom = File.ReadAllBytes(args[0]);
        byte[] seg = MIO0.mio0_decode(rom.Skip(0x108A40).ToArray());

        string json = File.ReadAllText(Path.Combine(args[1], "../../../orig/data/OtherTextures_NA.json"));
        var re = new Regex("\"FromSegmentAddress\" : \"02([0-9A-F]{6})\", \"Width\" : \"(\\d+)\", \"Height\" : \"(\\d+)\", \"Format\" : \"(\\w+)\"");
        var seen = new HashSet<string>();
        var rows = new List<string>();
        foreach (Match m in re.Matches(json)) {
            int off = Convert.ToInt32(m.Groups[1].Value, 16);
            int w = int.Parse(m.Groups[2].Value), h = int.Parse(m.Groups[3].Value);
            byte fmt = TextureFormats.ConvertStringToFormat(m.Groups[4].Value);
            int len = Bits(fmt) * w * h / 8;
            string key = string.Format("tex:{0:X}:{1:X2}:{2}x{3}:{4}", off, fmt, w, h, len);
            if (!seen.Add(key)) continue;
            Bitmap b = Decode(fmt, seg, off, len, w, h, null);
            rows.Add(key + "\t" + Hash(Rgba(b)) + "\t" + Encode(fmt, b));
        }

        const int palOff = 0x0;
        ushort[] pal = new ushort[256];
        for (int i = 0; i < 256; i++) pal[i] = (ushort)((seg[palOff + i * 2] << 8) | seg[palOff + i * 2 + 1]);
        byte[] fmts = { 0x00, 0x10, 0x18, 0x40, 0x48, 0x60, 0x68, 0x70, 0x80, 0x88, 0x90, 0x33 };
        int[] offs = { 0x0, 0x5900, 0x120B8, 0x162B8 };
        foreach (byte fmt in fmts) {
            foreach (int off in offs) {
                int w = 32, h = 32;
                int full = Bits(fmt) * w * h / 8;
                foreach (int len in new[] { full, full - 1 }) {
                    if (len != full && off != 0) continue;
                    Bitmap b = Decode(fmt, seg, off, len, w, h, pal);
                    rows.Add(string.Format("raw:{0:X}:{1:X2}:{2}x{3}:{4}:{5:X}", off, fmt, w, h, len, palOff)
                        + "\t" + Hash(Rgba(b)) + "\t" + Encode(fmt, b));
                }
            }
        }

        var sources = new[] {
            new { off = 0x0, fmt = (byte)0x10, w = 16, h = 16 },
            new { off = 0x5900, fmt = (byte)0x60, w = 16, h = 8 },
            new { off = 0x132B8, fmt = (byte)0x68, w = 64, h = 64 },
            new { off = 0x162B8, fmt = (byte)0x70, w = 32, h = 32 },
        };
        byte[] dsts = { 0x00, 0x10, 0x18, 0x60, 0x68, 0x70, 0x80, 0x88 };
        foreach (var s in sources) {
            Bitmap b = Decode(s.fmt, seg, s.off, Bits(s.fmt) * s.w * s.h / 8, s.w, s.h, null);
            foreach (byte d in dsts)
                rows.Add(string.Format("cross:{0:X}:{1:X2}:{2}x{3}:{4:X2}", s.off, s.fmt, s.w, s.h, d) + "\t" + Encode(d, b));
        }

        foreach (var r in rows) outw.WriteLine(r);
        outw.Flush();
    }
}
