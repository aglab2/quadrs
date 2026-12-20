// Oracle: segment bank state from the ORIGINAL Quad64 code.
// orig/src/AssemblyReader.cs is compiled in unmodified (ROM below is a stub that only serves
// readWordUnsigned). ROM.findAndSetSegment02, ROM.setSegment/clearSegments/GetSegBank and the
// MainForm 0x15/0x02 initialisation are copied verbatim; the level script traversal that drives
// segment loads is the same verbatim copy used by tools/oracle/levelscript.
// Rows (tab separated, first column = key):
//   jal:<i>                 target a0 a1 a2 a3        (findJALsInFunction(seg02_init))
//   seg02                   start end isMIO0 isFake uncompressedOffset
//   init:<seg>              start isMIO0 len sha1      (banks after ROM load)
//   <level>:G:<seg>         start isMIO0 len sha1 decodeSegmentAddress_safe(seg,0x40,null)
//   <level>:A<area>:<seg>   start isMIO0 len sha1 decodeSegmentAddress_safe(seg,0x40,area)
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using LIBMIO0;
using System.Security.Cryptography;
using Quad64.src;

namespace Quad64 {
    class ROM {
        static ROM instance;
        public static ROM Instance { get { if (instance == null) instance = new ROM(); return instance; } }
        public byte[] bytes;
        public uint readWordUnsigned(uint offset) {
            return (uint)(bytes[0 + offset] << 24 | bytes[1 + offset] << 16 | bytes[2 + offset] << 8 | bytes[3 + offset]);
        }
    }
}


class SegBank {
    public byte[] Data = null;
    public bool IsMIO0 = false;
    public uint SegStart = 0;
}

class SegmentsOracle {
    static byte[] bytes;
    static Dictionary<byte, SegBank> segData = new Dictionary<byte, SegBank>();
    static Dictionary<byte, Dictionary<byte, SegBank>> areaSegData = new Dictionary<byte, Dictionary<byte, SegBank>>();
    static ushort LevelID;

    static uint[] seg02_location = { 0x108A40, 0x114750 };
    static uint seg02_uncompressedOffset = 0;
    static bool seg02_isFakeMIO0 = false;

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
                    curAreaID = cmd[2];
                    setAreaSegmented0xE(cmd[2], data);
                    break;
                case 0x20:
                    curAreaID = null;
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

    static int readWord(uint offset) {
        return bytes[0 + offset] << 24 | bytes[1 + offset] << 16 | bytes[2 + offset] << 8 | bytes[3 + offset];
    }

    static void setSegmentBank(uint index, SegBank seg) {
        if (segData.ContainsKey((byte)index)) segData.Remove((byte)index);
        segData.Add((byte)index, seg);
    }

    static bool isSegmentMIO0(byte seg, byte? areaID) {
        SegBank segBank = GetSegBank(seg, areaID);
        if (segBank != null) return segBank.IsMIO0;
        else return false;
    }

    static List<AssemblyReader.JAL_CALL> findAndSetSegment02() {
        AssemblyReader ar = new AssemblyReader();
        List<AssemblyReader.JAL_CALL> func_calls;
        SegBank seg = new SegBank();
        uint seg02_init;
        uint RAMtoROM;
        if (bytes[0x3E] == 0x50) { seg02_init = 0x80244100; RAMtoROM = 0x80240800; }
        else if (bytes[0x3E] == 0x4A && bytes[0x3F] < 3) { seg02_init = 0x80248934; RAMtoROM = 0x80245000; }
        else if (bytes[0x3E] == 0x4A) { seg02_init = 0x8024B958; RAMtoROM = 0x80248000; }
        else if (bytes[0x3E] == 0x00) { seg02_init = 0x8024B968; RAMtoROM = 0x80248000; }
        else { seg02_init = 0x80248964; RAMtoROM = 0x80245000; }

        func_calls = ar.findJALsInFunction(seg02_init, RAMtoROM);
        for (int i = 0; i < func_calls.Count; i++) {
            if (func_calls[i].a0 == 0x2) {
                seg02_location = new[] { func_calls[i].a1, func_calls[i].a2 };
                if (readWordUnsigned(func_calls[i].a1) == 0x4D494F30) {
                    seg.IsMIO0 = true;
                    seg02_isFakeMIO0 = testIfMIO0IsFake(
                        func_calls[i].a1,
                        readWord(func_calls[i].a1 + 0x8),
                        readWord(func_calls[i].a1 + 0xC)
                     );
                    seg.SegStart = func_calls[i].a1;
                    seg02_uncompressedOffset = readWordUnsigned(func_calls[i].a1 + 0xC);
                }
            }
        }
        setSegmentBank(0x2, seg);
        return func_calls;
    }

    static SHA1 sha = SHA1.Create();

    static string bankRow(byte segId, SegBank b, byte? areaID, bool withResolve) {
        string hash = BitConverter.ToString(sha.ComputeHash(b.Data)).Replace("-", "").ToLower();
        string row = b.SegStart.ToString("X8") + "\t" + (b.IsMIO0 ? 1 : 0) + "\t" + b.Data.Length + "\t" + hash;
        if (withResolve) row += "\t" + decodeSegmentAddress_safe(segId, 0x40, areaID).ToString("X8");
        return row;
    }

    static void Main(string[] args) {
        bytes = File.ReadAllBytes(args[0]);
        Quad64.ROM.Instance.bytes = bytes;
        List<AssemblyReader.JAL_CALL> calls = findAndSetSegment02();
        for (int i = 0; i < calls.Count; i++)
            Console.WriteLine("jal:{0:D2}\t{1:X8}\t{2:X8}\t{3:X8}\t{4:X8}\t{5:X8}", i, calls[i].JAL_ADDRESS, calls[i].a0, calls[i].a1, calls[i].a2, calls[i].a3);
        Console.WriteLine("seg02\t{0:X8}\t{1:X8}\t{2}\t{3}\t{4:X8}", seg02_location[0], seg02_location[1], isSegmentMIO0(0x02, null) ? 1 : 0, seg02_isFakeMIO0 ? 1 : 0, seg02_uncompressedOffset);

        uint[] seg15 = seg15Location();
        setSegment(0x15, seg15[0], seg15[1], false, null);
        setSegment(0x02, seg02_location[0], seg02_location[1], isSegmentMIO0(0x02, null), seg02_isFakeMIO0, seg02_uncompressedOffset, null);
        foreach (var kvp in segData) Console.WriteLine("init:{0:X2}\t{1}", kvp.Key, bankRow(kvp.Key, kvp.Value, null, false));

        foreach (ushort id in levelIDs) {
            clearSegments();
            LevelID = id;
            parse(0x15, 0);
            foreach (var kvp in segData)
                Console.WriteLine("{0:X2}:G:{1:X2}\t{2}", id, kvp.Key, bankRow(kvp.Key, kvp.Value, null, true));
            foreach (var area in areaSegData)
                foreach (var kvp in area.Value)
                    Console.WriteLine("{0:X2}:A{1:X2}:{2:X2}\t{3}", id, area.Key, kvp.Key, bankRow(kvp.Key, kvp.Value, area.Key, true));
        }
    }
}
