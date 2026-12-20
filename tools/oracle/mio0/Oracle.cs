// Oracle: runs the ORIGINAL Quad64 MIO0 decoder (orig/src/MIO0/libmio0.cs) over a ROM
// and prints one line per MIO0 block: offset, dest_size, comp_offset, uncomp_offset, sha1(decoded).
// Build+run: 
using System;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using LIBMIO0;

class MioOracle {
    static void Main(string[] args) {
        byte[] rom = File.ReadAllBytes(args[0]);
        var sha = SHA1.Create();
        for (int off = 0; off + 16 <= rom.Length; off += 4) {
            if (rom[off] != 'M' || rom[off+1] != 'I' || rom[off+2] != 'O' || rom[off+3] != '0') continue;
            byte[] blk = rom.Skip(off).ToArray();
            MIO0_Header h = new MIO0_Header();
            if (!MIO0.decode_header(blk, ref h)) continue;
            // plausibility: offsets must lie inside the ROM and size be sane
            if (h.dest_size == 0 || h.dest_size > 0x400000 || off + h.comp_offset >= rom.Length || off + h.uncomp_offset >= rom.Length) continue;
            byte[] dec;
            try { dec = MIO0.mio0_decode(blk); } catch (Exception) { continue; }
            string hash = BitConverter.ToString(sha.ComputeHash(dec)).Replace("-", "").ToLower();
            Console.WriteLine("{0:X}\t{1}\t{2}\t{3}\t{4}\t{5}", off, h.dest_size, h.comp_offset, h.uncomp_offset, dec.Length, hash);
        }
    }
}
