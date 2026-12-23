// Oracle: golden regression fixtures (ticket 15). This is a partial of LevelScriptOracle from
// tools/oracle/mutation/Oracle.cs, which is compiled in unmodified: level loading (verbatim LevelScripts
// CMD_* copies), Object3D/Warp/WarpInstant updateROMData, ROM.setSegment with the fake-MIO0 rule and
// MIO0.mio0_decode all come from there / orig. This file only builds ROM variants and picks edits.
// Variants (every one is derived from the input ROM deterministically; Rust rebuilds them and checks rom:<v>):
//   us    the input ROM
//   fake  BoB (0x09) segment 0x07 re-packed as a fake MIO0 (all layout bits set, 2 zero bytes at the
//         compressed offset, raw data at uncompressed offset = compressed offset + 2) at 0x7D0000, and its
//         0x18 level script command at 0x405CC8 retargeted there
//   ext   the seg 0x15 level-select jump (0x0C) for level 0x1B at 0x2AC030 retargeted to level ID 0x30
// Known edits (same values in quad64-sm64/tests/regression/cases.rs):
//   O  model 0x7B, acts mask 0x15, pos (100,-200,300), rot (16,32,48), bparams 01 02 03 04, behavior 0x13001234
//   M  preset 0x055, pos (100,-200,300), yRot 90, bparams 0x12 0x34
//   S  preset unchanged, pos (100,-200,300), yRot 90, bparams 0x12 0x34
//   W/P from 0x77, to level 0x10, to area 0x02, to warp 0x33
//   I  trigger 0x1B, to area 0x03, teleport (100,-200,300)
// The edited item of each kind is the first one with a ROM address in level/area/index order, else the first one.
// Rows (tab separated, first column = key):
//   rom:<v>                    sha1 of the variant ROM
//   extra:<v>                  extra level IDs (hex2, comma separated, may be empty) that ROM.checkIfLevelIDIsInDictionary
//                              records for seg 0x15 CMD_0C commands while level 0x10 is loaded at startup
//   level:<v>:<id>             nAreas areaIDs nLevelScriptCmds sha1(dump lines + "\n") O/M/S counts per area | err msg
//   bank:<v>:<lvl>:<seg>       start isMIO0 len sha1  (GetSegBank(seg, null) after loading the level)
//   obj:<v>:<lvl>:<area>:<M|S>:<i>  address preset x y z yRot bp1 bp2
//   edit:<K>:<v>               level areaID index address
//   enc:<K>:<v>                bytes updateROMData writes for the edited item with its address forced to 0
//   diff:<K>:<v>:<addr>        old new  for every byte the single edit changes
//   sha1:<K>:<v>               sha1 of the variant ROM after only that edit
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using LIBMIO0;
using Quad64.src.LevelInfo;

partial class LevelScriptOracle {
    const uint BOB_SEG07_CMD = 0x405CC8;
    const uint FAKE_AT = 0x7D0000;
    const uint JUMP_1B = 0x2AC030;
    static readonly ushort[] probeLevels = { 0x09, 0x10, 0x1B, 0x30, 0x01, 0x03, 0x25, 0xFF };

    class Pick {
        public ushort level; public ushort area; public int index; public object item; public bool writable;
    }

    static string addrOf(string a) {
        return a == "N/A" ? "N/A" : uint.Parse(a.Substring(2), System.Globalization.NumberStyles.HexNumber).ToString("X8");
    }

    static void useRom(byte[] b) {
        bytes = b;
        segData.Clear();
        areaSegData.Clear();
        presetTables();
        uint[] seg15 = seg15Location();
        setSegment(0x15, seg15[0], seg15[1], false, null);
    }

    static void loadLevel(ushort id) {
        clearSegments();
        LevelID = id;
        dump.Clear();
        Areas.Clear();
        CurrentAreaID = 1;
        SpecialObjectPresets_8.Clear();
        SpecialObjectPresets_10.Clear();
        SpecialObjectPresets_12.Clear();
        AddMacroObjectEntries();
        parse(0x15, 0);
    }

    static byte[] buildFake(byte[] src) {
        byte[] b = (byte[])src.Clone();
        if (bytes[BOB_SEG07_CMD] != 0x18 || bytes[BOB_SEG07_CMD + 3] != 0x07) throw new Exception("unexpected BoB seg 07 command");
        uint start = readWordUnsigned(BOB_SEG07_CMD + 4), end = readWordUnsigned(BOB_SEG07_CMD + 8);
        byte[] raw = MIO0.mio0_decode(getSubArray_safe(src, start, end - start));
        int bits = (raw.Length + 31) / 32 * 4;
        int comp = 0x10 + bits;
        List<byte> f = new List<byte>(Encoding.ASCII.GetBytes("MIO0"));
        foreach (int w in new[] { raw.Length, comp, comp + 2 }) f.AddRange(new[] { (byte)(w >> 24), (byte)(w >> 16), (byte)(w >> 8), (byte)w });
        for (int i = 0; i < bits; i++) f.Add(0xFF);
        f.Add(0); f.Add(0);
        f.AddRange(raw);
        for (int i = 0; i < f.Count; i++) b[FAKE_AT + i] = f[i];
        uint fend = FAKE_AT + (uint)f.Count;
        foreach (var p in new[] { new { at = BOB_SEG07_CMD + 4, v = FAKE_AT }, new { at = BOB_SEG07_CMD + 8, v = fend } }) {
            b[p.at] = (byte)(p.v >> 24); b[p.at + 1] = (byte)(p.v >> 16); b[p.at + 2] = (byte)(p.v >> 8); b[p.at + 3] = (byte)p.v;
        }
        return b;
    }

    static byte[] buildExt(byte[] src) {
        byte[] b = (byte[])src.Clone();
        if (src[JUMP_1B] != 0x0C || readWordUnsigned(JUMP_1B + 4) != 0x1B) throw new Exception("unexpected 0x1B jump");
        b[JUMP_1B + 7] = 0x30;
        return b;
    }

    static string linesSha1(IEnumerable<string> lines) {
        StringBuilder sb = new StringBuilder();
        foreach (string l in lines) sb.Append(l).Append('\n');
        return sha1(Encoding.UTF8.GetBytes(sb.ToString()));
    }

    static void extra(string v) {
        loadLevel(0x10);
        HashSet<ushort> known = new HashSet<ushort>(levelIDs);
        List<string> ext = new List<string>();
        foreach (string line in dump) {
            string[] c = line.Split('\t');
            if (!c[0].StartsWith("15") || !c[2].StartsWith("0C")) continue;
            ushort id = (ushort)uint.Parse(c[2].Substring(8, 8), System.Globalization.NumberStyles.HexNumber);
            if (!known.Contains(id)) ext.Add(id.ToString("X2"));
        }
        Console.WriteLine("extra:" + v + "\t" + string.Join(",", ext));
    }

    static void level(string v, ushort id) {
        string row;
        try {
            loadLevel(id);
            row = Areas.Count + "\t" + string.Join(",", Areas.Select(a => a.AreaID.ToString("X2"))) + "\t" + dump.Count + "\t" +
                linesSha1(dump) + "\t" + string.Join(",", Areas.Select(a => a.Objects.Count + "/" + a.MacroObjects.Count + "/" + a.SpecialObjects.Count));
        } catch (Exception e) {
            row = "err\t" + e.GetType().Name;
        }
        Console.WriteLine("level:{0}:{1:X2}\t{2}", v, id, row);
    }

    static void bank(string v, ushort lvl, byte seg) {
        loadLevel(lvl);
        SegBank s = GetSegBank(seg, null);
        Console.WriteLine("bank:{0}:{1:X2}:{2:X2}\t{3:X8}\t{4}\t{5}\t{6}", v, lvl, seg, s.SegStart, s.IsMIO0 ? 1 : 0, s.Data.Length, sha1(s.Data));
    }

    static void placed(string v, ushort lvl) {
        loadLevel(lvl);
        foreach (Area a in Areas) {
            for (int l = 1; l < 3; l++) {
                List<Obj> list = l == 1 ? a.MacroObjects : a.SpecialObjects;
                for (int i = 0; i < list.Count; i++) {
                    Obj o = list[i];
                    Console.WriteLine("obj:{0}:{1:X2}:{2:X2}:{3}:{4}\t{5}\t{6:X4}\t{7}\t{8}\t{9}\t{10}\t{11:X2}\t{12:X2}", v, lvl, a.AreaID, kinds[l], i,
                        addrOf(o.Address), o.presetID, o.xPos, o.yPos, o.zPos, o.yRot, o.BP[0], o.BP[1]);
                }
            }
        }
    }

    static void knownEdit(Obj o, int l) {
        if (l == 0) {
            o.ModelID = 0x7B;
            for (int i = 0; i < 6; i++) o.Acts[i] = (0x15 & (1 << i)) != 0;
            o.AllActs = false;
            o.xRot = 16; o.yRot = 32; o.zRot = 48;
            o.BP[0] = 1; o.BP[1] = 2; o.BP[2] = 3; o.BP[3] = 4;
            o.Behavior = 0x13001234;
        } else {
            if (l == 1) o.presetID = 0x55;
            o.yRot = 90;
            o.BP[0] = 0x12; o.BP[1] = 0x34;
        }
        o.xPos = 100; o.yPos = -200; o.zPos = 300;
    }

    static void knownEdit(Warp w) {
        w.WarpFrom_ID = 0x77; w.WarpTo_LevelID = 0x10; w.WarpTo_AreaID = 0x02; w.WarpTo_WarpID = 0x33;
    }

    static void knownEdit(WarpInstant w) {
        w.TriggerID = 0x1B; w.AreaID = 0x03; w.TeleX = 100; w.TeleY = -200; w.TeleZ = 300;
    }

    static void consider(Pick[] picks, int k, ushort lvl, ushort area, int index, object item, string address) {
        bool writable = address != "N/A";
        if (picks[k] == null || (writable && !picks[k].writable))
            picks[k] = new Pick { level = lvl, area = area, index = index, item = item, writable = writable };
    }

    static void edits(string v, byte[] rom, ushort[] levels, string wanted) {
        Pick[] picks = new Pick[6];
        foreach (ushort id in levels) {
            loadLevel(id);
            foreach (Area a in Areas) {
                List<Obj>[] lists = { a.Objects, a.MacroObjects, a.SpecialObjects };
                for (int l = 0; l < 3; l++)
                    for (int i = 0; i < lists[l].Count; i++) consider(picks, l, id, a.AreaID, i, lists[l][i].Clone(), lists[l][i].Address);
                for (int p = 0; p < 2; p++) {
                    List<Warp> ws = p == 0 ? a.Warps : a.PaintingWarps;
                    for (int i = 0; i < ws.Count; i++) consider(picks, 3 + p, id, a.AreaID, i, copy(ws[i], p == 1), ws[i].Address);
                }
                for (int i = 0; i < a.InstantWarps.Count; i++) consider(picks, 5, id, a.AreaID, i, copy(a.InstantWarps[i]), a.InstantWarps[i].Address);
            }
        }
        Quad64.ROM r = Quad64.ROM.Instance;
        for (int k = 0; k < 6; k++) {
            if (!wanted.Contains(kinds[k]) || picks[k] == null) continue;
            Pick p = picks[k];
            byte[] edited = (byte[])rom.Clone();
            r.bytes = edited;
            string address;
            if (k < 3) {
                Obj o = (Obj)p.item;
                address = addrOf(o.Address);
                knownEdit(o, k);
                Console.WriteLine("enc:{0}:{1}\t{2}", kinds[k], v, encode(o, k));
                r.bytes = edited;
                o.updateROMData(k);
            } else if (k < 5) {
                Warp w = (Warp)p.item;
                address = addrOf(w.Address);
                knownEdit(w);
                w.updateROMData();
            } else {
                WarpInstant w = (WarpInstant)p.item;
                address = addrOf(w.Address);
                knownEdit(w);
                w.updateROMData();
            }
            Console.WriteLine("edit:{0}:{1}\t{2:X2}\t{3:X2}\t{4}\t{5}", kinds[k], v, p.level, p.area, p.index, address);
            for (int i = 0; i < rom.Length; i++)
                if (rom[i] != edited[i]) Console.WriteLine("diff:{0}:{1}:{2:X8}\t{3:X2}\t{4:X2}", kinds[k], v, i, rom[i], edited[i]);
            Console.WriteLine("sha1:{0}:{1}\t{2}", kinds[k], v, sha1(edited));
        }
    }

    static partial void Regression(string[] args, ref bool handled) {
        if (args.Length < 2 || Path.GetFileName(args[1].TrimEnd('/')) != "regression") return;
        handled = true;
        byte[] us = File.ReadAllBytes(args[0]);
        useRom(us);
        byte[] fake = buildFake(us);
        byte[] ext = buildExt(us);

        Console.WriteLine("rom:us\t" + sha1(us));
        extra("us");
        foreach (ushort id in probeLevels) level("us", id);
        edits("us", us, levelIDs, "OMSWPI");

        useRom(fake);
        Console.WriteLine("rom:fake\t" + sha1(fake));
        level("fake", 0x09);
        bank("fake", 0x09, 0x07);
        placed("fake", 0x09);
        edits("fake", fake, new ushort[] { 0x09 }, "MS");

        useRom(ext);
        Console.WriteLine("rom:ext\t" + sha1(ext));
        extra("ext");
        foreach (ushort id in probeLevels) level("ext", id);
    }
}
