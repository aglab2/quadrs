// Oracle: warps from the ORIGINAL Quad64 code. orig/src/LevelInfo/Warp.cs and WarpInstant.cs are compiled
// in unmodified; ROM, HexNumberTypeConverter and CustomSortedCategoryAttribute are stubs (the ROM stub
// carries the verbatim levelIDs table and writeByte/writeHalfword). The level script traversal is the
// verbatim copy from tools/oracle/levelscript; CMD_1F area bookkeeping (Level.CurrentAreaID,
// Level.getCurrentArea) and CMD_26/27/28 are copied verbatim minus the description strings.
// Rows (tab separated, first column = key):
//   <level>:<area>:W<i>   from toLevel toArea toWarp Address ToString()     (Area.Warps)
//   <level>:<area>:P<i>   from toLevel toArea toWarp Address ToString()     (Area.PaintingWarps)
//   <level>:<area>:I<i>   trigger toArea teleX teleY teleZ Address ToString() (Area.InstantWarps)
//   mutated               sha1 of the ROM after every warp of every level is mutated and written
//                         back with updateROMData (see mutate()).
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using LIBMIO0;
using Quad64.src.LevelInfo;

namespace Quad64 {
    class ROM {
        static ROM instance;
        public static ROM Instance { get { if (instance == null) instance = new ROM(); return instance; } }
        public byte[] bytes;
        public void writeHalfword(uint offset, short half) {
            bytes[offset + 0] = (byte)(half >> 8);
            bytes[offset + 1] = (byte)(half);
        }
        public void writeByte(uint offset, byte b) {
            bytes[offset] = b;
        }
        public Dictionary<string, ushort> levelIDs = new Dictionary<string, ushort>
        {
            { "[C01] Bob-omb Battlefield", 0x09 },
            { "[C02] Whomp's Fortress", 0x18 },
            { "[C03] Jolly Roger Bay", 0x0C },
            { "[C04] Cool Cool Mountain", 0x05 },
            { "[C05] Big Boo's Haunt", 0x04 },
            { "[C06] Hazy Maze Cave", 0x07 },
            { "[C07] Lethal Lava Land", 0x16 },
            { "[C08] Shifting Sand Land", 0x08 },
            { "[C09] Dire Dire Docks", 0x17 },
            { "[C10] Snowman's Land", 0x0A },
            { "[C11] Wet Dry World", 0x0B },
            { "[C12] Tall Tall Mountain", 0x24 },
            { "[C13] Tiny Huge Island", 0x0D },
            { "[C14] Tick Tock Clock", 0x0E },
            { "[C15] Rainbow Ride", 0x0F },
            { "[OW1] Castle Grounds", 0x10 },
            { "[OW2] Inside Castle", 0x06 },
            { "[OW3] Castle Courtyard", 0x1A },
            { "[BC1] Bowser Course 1", 0x11 },
            { "[BC2] Bowser Course 2", 0x13 },
            { "[BC3] Bowser Course 3", 0x15 },
            { "[MCL] Metal Cap", 0x1C },
            { "[WCL] Wing Cap", 0x1D },
            { "[VCL] Vanish Cap", 0x12 },
            { "[BB1] Bowser Battle 1", 0x1E },
            { "[BB2] Bowser Battle 2", 0x21 },
            { "[BB3] Bowser Battle 3", 0x22 },
            { "[SC1] Secret Aquarium", 0x14 },
            { "[SC2] Rainbow Clouds", 0x1F },
            { "[SC3] End Cake Picture", 0x19 },
            { "[SlC] Peach's Secret Slide", 0x1B }
        };
    }
}

namespace Quad64.src.LevelInfo {
    public class HexNumberTypeConverter : TypeConverter { }
    public class CustomSortedCategoryAttribute : CategoryAttribute {
        public CustomSortedCategoryAttribute(string category, ushort categoryPos, ushort totalCategories) : base(category) { }
    }
}

class OracleArea {
    public ushort AreaID;
    public List<Warp> Warps = new List<Warp>();
    public List<Warp> PaintingWarps = new List<Warp>();
    public List<WarpInstant> InstantWarps = new List<WarpInstant>();
}

class SegBank {
    public byte[] Data = null;
    public bool IsMIO0 = false;
    public uint SegStart = 0;
}

class WarpsOracle {
    static List<OracleArea> Areas = new List<OracleArea>();
    static ushort CurrentAreaID;

    static OracleArea getCurrentArea() {
        foreach (OracleArea a in Areas)
            if (a.AreaID == CurrentAreaID)
                return a;
        return Areas[0];
    }

    static bool isSegmentMIO0(byte seg, byte? areaID) {
        SegBank segBank = GetSegBank(seg, areaID);
        if (segBank != null) return segBank.IsMIO0;
        else return false;
    }

    static uint decodeSegmentAddress(byte segment, uint offset, byte? areaID) {
        SegBank seg = GetSegBank(segment, areaID);
        if (seg.IsMIO0)
            throw new System.ArgumentException("Cannot decode segment address from MIO0 data. (decodeSegmentAddress 2)");
        return seg.SegStart + offset;
    }

    static void CMD_26(byte[] cmd, byte seg, uint off, byte? areaID) {
        Warp warp = new Warp(false);
        if (isSegmentMIO0(seg, areaID)) {
            warp.MakeReadOnly();
            warp.Address = "N/A";
        } else {
            warp.Address = "0x" + decodeSegmentAddress(seg, off, areaID).ToString("X");
        }
        warp.WarpFrom_ID = cmd[2];
        warp.WarpTo_LevelID = cmd[3];
        warp.WarpTo_AreaID = cmd[4];
        warp.WarpTo_WarpID = cmd[5];
        getCurrentArea().Warps.Add(warp);
    }

    static void CMD_27(byte[] cmd, byte seg, uint off, byte? areaID) {
        Warp warp = new Warp(true);
        if (isSegmentMIO0(seg, areaID)) {
            warp.MakeReadOnly();
            warp.Address = "N/A";
        } else {
            warp.Address = "0x" + decodeSegmentAddress(seg, off, areaID).ToString("X");
        }
        warp.WarpFrom_ID = cmd[2];
        warp.WarpTo_LevelID = cmd[3];
        warp.WarpTo_AreaID = cmd[4];
        warp.WarpTo_WarpID = cmd[5];
        getCurrentArea().PaintingWarps.Add(warp);
    }

    static void CMD_28(byte[] cmd, byte seg, uint off, byte? areaID) {
        WarpInstant warp = new WarpInstant();
        if (isSegmentMIO0(seg, areaID)) {
            warp.MakeReadOnly();
            warp.Address = "N/A";
        } else {
            warp.Address = "0x" + decodeSegmentAddress(seg, off, areaID).ToString("X");
        }
        warp.TriggerID = cmd[2];
        warp.AreaID = cmd[3];
        warp.TeleX = (short)bytesToInt(cmd, 4, 2);
        warp.TeleY = (short)bytesToInt(cmd, 6, 2);
        warp.TeleZ = (short)bytesToInt(cmd, 8, 2);
        getCurrentArea().InstantWarps.Add(warp);
    }

    static void CMD_1F(byte[] cmd, byte[] data, ref byte? refAreaID) {
        byte areaID = cmd[2];
        refAreaID = areaID;
        setAreaSegmented0xE(areaID, data);
        OracleArea newArea = new OracleArea();
        newArea.AreaID = areaID;
        Areas.Add(newArea);
        CurrentAreaID = areaID;
    }

    static void mutate(Warp w) {
        w.WarpFrom_ID ^= 0xA5;
        w.WarpTo_LevelID ^= 0x3C;
        w.WarpTo_AreaID ^= 0x0F;
        w.WarpTo_WarpID ^= 0x5A;
        w.updateROMData();
    }

    static void mutate(WarpInstant w) {
        w.TriggerID ^= 0xA5;
        w.AreaID ^= 0x0F;
        w.TeleX ^= 0x1234;
        w.TeleY ^= unchecked((short)0x8001);
        w.TeleZ ^= 0x7F7F;
        w.updateROMData();
    }

    static byte[] bytes;
    static Dictionary<byte, SegBank> segData = new Dictionary<byte, SegBank>();
    static Dictionary<byte, Dictionary<byte, SegBank>> areaSegData = new Dictionary<byte, Dictionary<byte, SegBank>>();
    static ushort LevelID;

    static readonly ushort[] levelIDs = {
        0x09, 0x18, 0x0C, 0x05, 0x04, 0x07, 0x16, 0x08, 0x17, 0x0A, 0x0B, 0x24, 0x0D, 0x0E, 0x0F,
        0x10, 0x06, 0x1A, 0x11, 0x13, 0x15, 0x1C, 0x1D, 0x12, 0x1E, 0x21, 0x22, 0x14, 0x1F, 0x19, 0x1B
    };

    static uint bytesToInt(byte[] b, int offset, int length) {
        switch (length) {
            case 1: return b[0 + offset];
            case 2: return (uint)(b[0 + offset] << 8 | b[1 + offset]);
            case 3: return (uint)(b[0 + offset] << 16 | b[1 + offset] << 8 | b[2 + offset]);
            default: return (uint)(b[0 + offset] << 24 | b[1 + offset] << 16 | b[2 + offset] << 8 | b[3 + offset]);
        }
    }

    static uint readWordUnsigned(uint offset) {
        return (uint)(bytes[0 + offset] << 24 | bytes[1 + offset] << 16 | bytes[2 + offset] << 8 | bytes[3 + offset]);
    }

    static ushort readHalfwordUnsigned(uint offset) {
        return (ushort)(bytes[0 + offset] << 8 | bytes[1 + offset]);
    }

    static void clearSegments() {
        foreach (KeyValuePair<byte, SegBank> kvp in segData.ToArray()) {
            if ((new[] { 0x15, 2 }).Contains(kvp.Key)) continue;
            segData.Remove(kvp.Key);
        }
        areaSegData.Clear();
    }

    static void setSegment(uint index, uint segmentStart, uint segmentEnd, bool isMIO0, byte? areaID) {
        setSegment(index, segmentStart, segmentEnd, isMIO0, false, 0, areaID);
    }

    static void setSegment(uint index, uint segmentStart, uint segmentEnd, bool isMIO0, bool fakeMIO0, uint uncompressedOffset, byte? areaID) {
        if (segmentStart > segmentEnd) return;
        SegBank seg = new SegBank();
        if (!isMIO0) {
            seg.SegStart = segmentStart;
            seg.IsMIO0 = false;
            uint size = segmentEnd - segmentStart;
            seg.Data = new byte[size];
            for (uint i = 0; i < size; i++) seg.Data[i] = bytes[segmentStart + i];
        } else {
            if (fakeMIO0) {
                seg.SegStart = segmentStart + uncompressedOffset;
                seg.IsMIO0 = false;
            } else {
                seg.IsMIO0 = true;
            }
            seg.Data = MIO0.mio0_decode(getSubArray_safe(bytes, segmentStart, segmentEnd - segmentStart));
        }
        if (areaID != null) {
            if (!areaSegData.ContainsKey(areaID.Value)) areaSegData.Add(areaID.Value, new Dictionary<byte, SegBank>());
            else if (areaSegData[areaID.Value].ContainsKey((byte)index)) areaSegData[areaID.Value].Remove((byte)index);
            areaSegData[areaID.Value].Add((byte)index, seg);
        } else {
            if (segData.ContainsKey((byte)index)) segData.Remove((byte)index);
            segData.Add((byte)index, seg);
        }
    }

    static SegBank GetSegBank(ushort seg, byte? areaID) {
        if (areaID != null && areaSegData.ContainsKey(areaID.Value) && areaSegData[areaID.Value].ContainsKey((byte)seg))
            return areaSegData[areaID.Value][(byte)seg];
        else if (segData.ContainsKey((byte)seg))
            return segData[(byte)seg];
        return null;
    }

    static byte[] getSegment(ushort seg, byte? areaID) {
        SegBank b = GetSegBank(seg, areaID);
        return b == null ? null : b.Data;
    }

    static uint decodeSegmentAddress_safe(byte segment, uint offset, byte? areaID) {
        SegBank seg = GetSegBank(segment, areaID);
        if (seg == null) return 0xFFFFFFFF;
        if (seg.IsMIO0) return 0xFFFFFFFF;
        return seg.SegStart + offset;
    }

    static byte[] getSubArray_safe(byte[] arr, uint offset, long size) {
        if (arr == null || arr.Length <= offset) return new byte[size];
        if ((arr.Length - offset) < size) size = (arr.Length - offset);
        byte[] newArr = new byte[size];
        Array.Copy(arr, offset, newArr, 0, size);
        return newArr;
    }

    static bool testIfMIO0IsFake(uint startAddr, int compOff, int uncompOff) {
        if (uncompOff - compOff == 2) {
            if (readHalfwordUnsigned((uint)(startAddr + compOff)) == 0x0000) return true;
        }
        return false;
    }

    static void addLSCommandToDump(byte[] cmd, byte seg, uint offset, byte? areaID) { }

    static int parse(byte seg, uint off) {
        if (seg == 0) return -1;
        byte[] data = getSegment(seg, null);
        bool end = false;
        int endCmd = 0;
        byte? curAreaID = null;
        while (!end) {
            byte cmdLen = data[off + 1];
            byte[] cmd = getSubArray_safe(data, off, cmdLen);
            bool alreadyAdded = false;
            switch (cmd[0]) {
                case 0x00:
                case 0x01:
                    CMD_00(cmd, seg, off, curAreaID);
                    alreadyAdded = true;
                    break;
                case 0x02:
                    endCmd = 2;
                    end = true;
                    break;
                case 0x05:
                    endCmd = CMD_05(cmd, seg, off, curAreaID);
                    alreadyAdded = true;
                    end = true;
                    break;
                case 0x06:
                    if (CMD_06(cmd, seg, off, curAreaID) == 0x02) {
                        end = true;
                        endCmd = 2;
                    }
                    alreadyAdded = true;
                    break;
                case 0x07:
                    end = true;
                    endCmd = 0x07;
                    break;
                case 0x0C:
                    CMD_0C(cmd, seg, off, curAreaID);
                    alreadyAdded = true;
                    break;
                case 0x17:
                    setSegment(cmd[3], bytesToInt(cmd, 4, 4), bytesToInt(cmd, 8, 4), false, null);
                    break;
                case 0x18:
                case 0x1A:
                    CMD_18(cmd);
                    break;
                case 0x1F:
                    CMD_1F(cmd, data, ref curAreaID);
                    break;
                case 0x20:
                    curAreaID = null;
                    break;
                case 0x26:
                    CMD_26(cmd, seg, off, curAreaID);
                    break;
                case 0x27:
                    CMD_27(cmd, seg, off, curAreaID);
                    break;
                case 0x28:
                    CMD_28(cmd, seg, off, curAreaID);
                    break;
            }
            if (!alreadyAdded) addLSCommandToDump(cmd, seg, off, curAreaID);
            off += cmdLen;
        }
        return endCmd;
    }

    static void CMD_00(byte[] cmd, byte org_seg, uint org_off, byte? areaID) {
        byte seg = cmd[3];
        uint start = bytesToInt(cmd, 4, 4);
        uint end = bytesToInt(cmd, 8, 4);
        uint off = bytesToInt(cmd, 13, 3);
        setSegment(seg, start, end, false, null);
        if (seg == 0x14) {
            addLSCommandToDump(cmd, org_seg, org_off, areaID);
            return;
        }
        addLSCommandToDump(cmd, org_seg, org_off, areaID);
        parse(seg, off);
    }

    static int CMD_05(byte[] cmd, byte currentSeg, uint currentOff, byte? areaID) {
        byte seg = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        addLSCommandToDump(cmd, currentSeg, currentOff, areaID);
        if (seg == currentSeg) {
            if ((long)off - (long)currentOff == -4) return 0x02;
        }
        return parse(seg, off);
    }

    static int CMD_06(byte[] cmd, byte org_seg, uint org_off, byte? areaID) {
        byte seg = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        addLSCommandToDump(cmd, org_seg, org_off, areaID);
        return parse(seg, off);
    }

    static void CMD_0C(byte[] cmd, byte org_seg, uint org_off, byte? areaID) {
        var lvlcheck = bytesToInt(cmd, 4, 4);
        addLSCommandToDump(cmd, org_seg, org_off, areaID);
        if (org_seg == 0x15) {
            if (lvlcheck == LevelID) {
                byte seg = cmd[8];
                uint off = bytesToInt(cmd, 9, 3);
                parse(seg, off);
            }
        }
    }

    static void CMD_18(byte[] cmd) {
        byte seg = cmd[3];
        uint start = bytesToInt(cmd, 4, 4);
        uint end = bytesToInt(cmd, 8, 4);
        byte[] MIO0_header = getSubArray_safe(bytes, start, 0x10);
        if (bytesToInt(MIO0_header, 0, 4) == 0x4D494F30) {
            int compressedOffset = (int)bytesToInt(MIO0_header, 0x8, 4);
            int uncompressedOffset = (int)bytesToInt(MIO0_header, 0xC, 4);
            bool isFakeMIO0 = testIfMIO0IsFake(start, compressedOffset, uncompressedOffset);
            setSegment(seg, start, end, true, isFakeMIO0, (uint)uncompressedOffset, null);
        }
    }

    static bool isPerAreaBank0E(byte[] segData) {
        if (segData.Length < 0x6000) return false;
        uint offset = 0x5FFC;
        return ((segData[0 + offset] << 24 | segData[1 + offset] << 16 | segData[2 + offset] << 8 | segData[3 + offset]) == 0x4BC9189A);
    }

    static void setAreaSegmented0xE(byte areaID, byte[] segData) {
        if (!isPerAreaBank0E(segData)) return;
        uint offset = 0x5F00 + (uint)areaID * 0x10;
        uint start = (uint)((segData[offset] << 24) | (segData[offset + 1] << 16) | (segData[offset + 2] << 8) | segData[offset + 3]);
        offset += 4;
        uint end = (uint)((segData[offset] << 24) | (segData[offset + 1] << 16) | (segData[offset + 2] << 8) | segData[offset + 3]);
        setSegment(0xE, start, end, false, areaID);
    }

    static uint[] seg15Location() {
        if (bytes[0x3E] == 0x45) return new[] { readWordUnsigned(0x2A622C), readWordUnsigned(0x2A6230) };
        if (bytes[0x3E] == 0x50) return new uint[] { 0x28CEE0, 0x28D8F0 };
        if (bytes[0x3E] == 0x4A) return bytes[0x3F] < 3 ? new uint[] { 0x2AA240, 0x2AAC50 } : new uint[] { 0x286AC0, 0x2874D0 };
        return new uint[] { 0x298AE0, 0x2994F0 };
    }

    static void Main(string[] args) {
        bytes = File.ReadAllBytes(args[0]);
        Quad64.ROM.Instance.bytes = (byte[])bytes.Clone();
        uint[] seg15 = seg15Location();
        setSegment(0x15, seg15[0], seg15[1], false, null);
        foreach (ushort id in levelIDs) {
            clearSegments();
            LevelID = id;
            Areas.Clear();
            CurrentAreaID = 1;
            parse(0x15, 0);
            foreach (OracleArea a in Areas) {
                for (int i = 0; i < a.Warps.Count; i++) {
                    Warp w = a.Warps[i];
                    Console.WriteLine("{0:X2}:{1:X2}:W{2:D2}\t{3:X2}\t{4:X2}\t{5:X2}\t{6:X2}\t{7}\t{8}", id, a.AreaID, i, w.WarpFrom_ID, w.WarpTo_LevelID, w.WarpTo_AreaID, w.WarpTo_WarpID, w.Address, w.ToString());
                }
                for (int i = 0; i < a.PaintingWarps.Count; i++) {
                    Warp w = a.PaintingWarps[i];
                    Console.WriteLine("{0:X2}:{1:X2}:P{2:D2}\t{3:X2}\t{4:X2}\t{5:X2}\t{6:X2}\t{7}\t{8}", id, a.AreaID, i, w.WarpFrom_ID, w.WarpTo_LevelID, w.WarpTo_AreaID, w.WarpTo_WarpID, w.Address, w.ToString());
                }
                for (int i = 0; i < a.InstantWarps.Count; i++) {
                    WarpInstant w = a.InstantWarps[i];
                    Console.WriteLine("{0:X2}:{1:X2}:I{2:D2}\t{3:X2}\t{4:X2}\t{5}\t{6}\t{7}\t{8}\t{9}", id, a.AreaID, i, w.TriggerID, w.AreaID, w.TeleX, w.TeleY, w.TeleZ, w.Address, w.ToString());
                }
            }
            foreach (OracleArea a in Areas) {
                foreach (Warp w in a.Warps) mutate(w);
                foreach (Warp w in a.PaintingWarps) mutate(w);
                foreach (WarpInstant w in a.InstantWarps) mutate(w);
            }
        }
        string hash = BitConverter.ToString(SHA1.Create().ComputeHash(Quad64.ROM.Instance.bytes)).Replace("-", "").ToLower();
        Console.WriteLine("mutated\t" + hash);
    }
}
