// Oracle: behavior scripts, behavior names and object combos from the ORIGINAL Quad64 code.
// Compiled in unmodified: orig/src/Scripts/BehaviorScripts.cs and the orig/src/JSON loaders
// (BehaviorNameFile, ModelComboFile, BehaviorNameEntry, ModelCombo, ObjectComboEntry) with Newtonsoft.Json.
// Stubbed: Quad64.ROM (getSegment/getSubArray_safe/decodeSegmentAddress_safe/Region), Globals (behavior name
// and combo lists, lookup and path selection copied verbatim), ScriptDumpCommandInfo. Segment banks come from
// the level script traversal copied verbatim from tools/oracle/segments (level 0x10 loads segment 0x13).
// Rows (tab separated, first column = key):
//   region                    ROM_Region getDefaultObjectComboPath() getDefaultBehaviorNamesPath()
//   name:<i>                  behavior name
//   lookup:<beh>              getBehaviorNameEntryFromSegAddress(beh).Name
//   combo:<file>:<i>          name modelID modelAddress behavior behaviorName BP1..4_NAME BP1..4_DESCRIPTION
//   beh:<beh>:<i>             segAddress romAddress bytes description   (BehaviorScripts.parse dump)
//   beh:<beh>:err             exception type when parse throws
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using LIBMIO0;
using Quad64.src.JSON;

namespace OpenTK { }
namespace Quad64.src.LevelInfo { }

namespace Quad64 {
    enum ROM_Region { JAPAN, JAPAN_SHINDOU, NORTH_AMERICA, EUROPE, CHINESE_IQUE };

    class ScriptDumpCommandInfo {
        public byte[] data;
        public uint romAddress, segAddress;
        public string description;
    }

    class ROM {
        static ROM instance;
        public static ROM Instance { get { if (instance == null) instance = new ROM(); return instance; } }
        public ROM_Region Region = ROM_Region.NORTH_AMERICA;
        public byte[] getSegment(ushort seg, byte? areaID) { return BehaviorOracle.getSegment(seg, areaID); }
        public byte[] getSubArray_safe(byte[] arr, uint offset, long size) { return BehaviorOracle.getSubArray_safe(arr, offset, size); }
        public uint decodeSegmentAddress_safe(byte segment, uint offset, byte? areaID) { return BehaviorOracle.decodeSegmentAddress_safe(segment, offset, areaID); }
    }

    class Globals {
        public static List<ObjectComboEntry> objectComboEntries = new List<ObjectComboEntry>();
        public static List<BehaviorNameEntry> behaviorNameEntries = new List<BehaviorNameEntry>();

        public static BehaviorNameEntry getBehaviorNameEntryFromSegAddress(uint address)
        {
            foreach (BehaviorNameEntry entry in behaviorNameEntries)
            {
                if (entry.Behavior == address)
                    return entry;
            }

            BehaviorNameEntry new_bne = new BehaviorNameEntry("Undefined Behavior", address);
            behaviorNameEntries.Add(new_bne);

            return behaviorNameEntries[behaviorNameEntries.Count - 1];
        }

        public static string getDefaultObjectComboPath()
        {
            switch (ROM.Instance.Region)
            {
                default:
                case ROM_Region.NORTH_AMERICA:
                    return "./data/ObjectCombos_NA.json";
                case ROM_Region.EUROPE:
                    return "./data/ObjectCombos_EU.json";
                case ROM_Region.JAPAN:
                    return "./data/ObjectCombos_JP.json";
                case ROM_Region.JAPAN_SHINDOU:
                    return "./data/ObjectCombos_JS.json";
                case ROM_Region.CHINESE_IQUE:
                    return "./data/ObjectCombos_IQ.json";
            }
        }

        public static string getDefaultBehaviorNamesPath()
        {
            switch (ROM.Instance.Region)
            {
                default:
                    return "./data/BehaviorNames.json";
            }
        }
    }
}

class SegBank {
    public byte[] Data = null;
    public bool IsMIO0 = false;
    public uint SegStart = 0;
}

class BehaviorOracle {
    static byte[] bytes;
    static Dictionary<byte, SegBank> segData = new Dictionary<byte, SegBank>();
    static Dictionary<byte, Dictionary<byte, SegBank>> areaSegData = new Dictionary<byte, Dictionary<byte, SegBank>>();
    static ushort LevelID;

    internal static uint bytesToInt(byte[] b, int offset, int length) {
        switch (length) {
            case 1: return b[0 + offset];
            case 2: return (uint)(b[0 + offset] << 8 | b[1 + offset]);
            case 3: return (uint)(b[0 + offset] << 16 | b[1 + offset] << 8 | b[2 + offset]);
            default: return (uint)(b[0 + offset] << 24 | b[1 + offset] << 16 | b[2 + offset] << 8 | b[3 + offset]);
        }
    }

    internal static uint readWordUnsigned(uint offset) {
        return (uint)(bytes[0 + offset] << 24 | bytes[1 + offset] << 16 | bytes[2 + offset] << 8 | bytes[3 + offset]);
    }

    internal static ushort readHalfwordUnsigned(uint offset) {
        return (ushort)(bytes[0 + offset] << 8 | bytes[1 + offset]);
    }

    internal static void clearSegments() {
        foreach (KeyValuePair<byte, SegBank> kvp in segData.ToArray()) {
            if ((new[] { 0x15, 2 }).Contains(kvp.Key)) continue;
            segData.Remove(kvp.Key);
        }
        areaSegData.Clear();
    }

    internal static void setSegment(uint index, uint segmentStart, uint segmentEnd, bool isMIO0, byte? areaID) {
        setSegment(index, segmentStart, segmentEnd, isMIO0, false, 0, areaID);
    }

    internal static void setSegment(uint index, uint segmentStart, uint segmentEnd, bool isMIO0, bool fakeMIO0, uint uncompressedOffset, byte? areaID) {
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

    internal static SegBank GetSegBank(ushort seg, byte? areaID) {
        if (areaID != null && areaSegData.ContainsKey(areaID.Value) && areaSegData[areaID.Value].ContainsKey((byte)seg))
            return areaSegData[areaID.Value][(byte)seg];
        else if (segData.ContainsKey((byte)seg))
            return segData[(byte)seg];
        return null;
    }

    internal static byte[] getSegment(ushort seg, byte? areaID) {
        SegBank b = GetSegBank(seg, areaID);
        return b == null ? null : b.Data;
    }

    internal static uint decodeSegmentAddress_safe(byte segment, uint offset, byte? areaID) {
        SegBank seg = GetSegBank(segment, areaID);
        if (seg == null) return 0xFFFFFFFF;
        if (seg.IsMIO0) return 0xFFFFFFFF;
        return seg.SegStart + offset;
    }

    internal static byte[] getSubArray_safe(byte[] arr, uint offset, long size) {
        if (arr == null || arr.Length <= offset) return new byte[size];
        if ((arr.Length - offset) < size) size = (arr.Length - offset);
        byte[] newArr = new byte[size];
        Array.Copy(arr, offset, newArr, 0, size);
        return newArr;
    }

    internal static bool testIfMIO0IsFake(uint startAddr, int compOff, int uncompOff) {
        if (uncompOff - compOff == 2) {
            if (readHalfwordUnsigned((uint)(startAddr + compOff)) == 0x0000) return true;
        }
        return false;
    }

    internal static void addLSCommandToDump(byte[] cmd, byte seg, uint offset, byte? areaID) { }

    internal static int parse(byte seg, uint off) {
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

    internal static void CMD_00(byte[] cmd, byte org_seg, uint org_off, byte? areaID) {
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

    internal static int CMD_05(byte[] cmd, byte currentSeg, uint currentOff, byte? areaID) {
        byte seg = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        addLSCommandToDump(cmd, currentSeg, currentOff, areaID);
        if (seg == currentSeg) {
            if ((long)off - (long)currentOff == -4) return 0x02;
        }
        return parse(seg, off);
    }

    internal static int CMD_06(byte[] cmd, byte org_seg, uint org_off, byte? areaID) {
        byte seg = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        addLSCommandToDump(cmd, org_seg, org_off, areaID);
        return parse(seg, off);
    }

    internal static void CMD_0C(byte[] cmd, byte org_seg, uint org_off, byte? areaID) {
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

    internal static void CMD_18(byte[] cmd) {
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

    internal static bool isPerAreaBank0E(byte[] segData) {
        if (segData.Length < 0x6000) return false;
        uint offset = 0x5FFC;
        return ((segData[0 + offset] << 24 | segData[1 + offset] << 16 | segData[2 + offset] << 8 | segData[3 + offset]) == 0x4BC9189A);
    }

    internal static void setAreaSegmented0xE(byte areaID, byte[] segData) {
        if (!isPerAreaBank0E(segData)) return;
        uint offset = 0x5F00 + (uint)areaID * 0x10;
        uint start = (uint)((segData[offset] << 24) | (segData[offset + 1] << 16) | (segData[offset + 2] << 8) | segData[offset + 3]);
        offset += 4;
        uint end = (uint)((segData[offset] << 24) | (segData[offset + 1] << 16) | (segData[offset + 2] << 8) | segData[offset + 3]);
        setSegment(0xE, start, end, false, areaID);
    }

    internal static uint[] seg15Location() {
        if (bytes[0x3E] == 0x45) return new[] { readWordUnsigned(0x2A622C), readWordUnsigned(0x2A6230) };
        if (bytes[0x3E] == 0x50) return new uint[] { 0x28CEE0, 0x28D8F0 };
        if (bytes[0x3E] == 0x4A) return bytes[0x3F] < 3 ? new uint[] { 0x2AA240, 0x2AAC50 } : new uint[] { 0x286AC0, 0x2874D0 };
        return new uint[] { 0x298AE0, 0x2994F0 };
    }

    static void checkRegion(Quad64.ROM rom) {
        if (bytes[0x3E] == 0x45)
            rom.Region = Quad64.ROM_Region.NORTH_AMERICA;
        else if (bytes[0x3E] == 0x50)
            rom.Region = Quad64.ROM_Region.EUROPE;
        else if (bytes[0x3E] == 0x4A)
        {
            if (bytes[0x3F] < 3)
                rom.Region = Quad64.ROM_Region.JAPAN;
            else
                rom.Region = Quad64.ROM_Region.JAPAN_SHINDOU;
        }
        else if (bytes[0x3E] == 0x00)
        {
            rom.Region = Quad64.ROM_Region.CHINESE_IQUE;
        }
    }

    static string esc(string s) {
        if (s == null) return "<null>";
        return s.Replace("\\", "\\\\").Replace("\t", "\\t").Replace("\r", "\\r").Replace("\n", "\\n");
    }

    static string hex(byte[] b) {
        return BitConverter.ToString(b).Replace("-", "");
    }

    static string dataDir;

    static void Main(string[] args) {
        dataDir = Path.Combine(args[1], "../../../quad64-sm64/data");
        string newtonsoft = Path.Combine(args[1], "../../../orig/packages/Newtonsoft.Json.13.0.1/lib/net45/Newtonsoft.Json.dll");
        AppDomain.CurrentDomain.AssemblyResolve += (s, e) =>
            e.Name.StartsWith("Newtonsoft.Json") ? Assembly.LoadFrom(newtonsoft) : null;
        System.Threading.Thread.CurrentThread.CurrentCulture = System.Globalization.CultureInfo.InvariantCulture;
        bytes = File.ReadAllBytes(args[0]);
        Run();
    }

    static string dataPath(string defaultPath) {
        return Path.Combine(dataDir, Path.GetFileName(defaultPath));
    }

    static void Run() {
        Quad64.ROM rom = Quad64.ROM.Instance;
        checkRegion(rom);
        Console.WriteLine("region\t{0}\t{1}\t{2}", rom.Region, Path.GetFileName(Quad64.Globals.getDefaultObjectComboPath()), Path.GetFileName(Quad64.Globals.getDefaultBehaviorNamesPath()));

        BehaviorNameFile.parseBehaviorNames(dataPath(Quad64.Globals.getDefaultBehaviorNamesPath()));
        List<BehaviorNameEntry> names = new List<BehaviorNameEntry>(Quad64.Globals.behaviorNameEntries);
        for (int i = 0; i < names.Count; i++)
            Console.WriteLine("name:{0:D4}\t{1:X8}\t{2}", i, names[i].Behavior, esc(names[i].Name));

        SortedSet<uint> behaviors = new SortedSet<uint>();
        foreach (BehaviorNameEntry e in names) behaviors.Add(e.Behavior);

        Quad64.ROM_Region original = rom.Region;
        foreach (Quad64.ROM_Region region in new[] { Quad64.ROM_Region.NORTH_AMERICA, Quad64.ROM_Region.EUROPE, Quad64.ROM_Region.JAPAN, Quad64.ROM_Region.JAPAN_SHINDOU, Quad64.ROM_Region.CHINESE_IQUE }) {
            rom.Region = region;
            string file = Path.GetFileNameWithoutExtension(Quad64.Globals.getDefaultObjectComboPath()).Substring("ObjectCombos_".Length);
            Quad64.Globals.objectComboEntries.Clear();
            ModelComboFile.parseObjectCombos(dataPath(Quad64.Globals.getDefaultObjectComboPath()));
            List<ObjectComboEntry> combos = Quad64.Globals.objectComboEntries;
            for (int i = 0; i < combos.Count; i++) {
                ObjectComboEntry c = combos[i];
                Console.WriteLine("combo:{0}:{1:D4}\t{2}\t{3:X2}\t{4:X8}\t{5:X8}\t{6}\t{7}\t{8}\t{9}\t{10}\t{11}\t{12}\t{13}\t{14}",
                    file, i, esc(c.Name), c.ModelID, c.ModelSegmentAddress, c.Behavior, esc(c.BehaviorName),
                    esc(c.BP1_NAME), esc(c.BP2_NAME), esc(c.BP3_NAME), esc(c.BP4_NAME),
                    esc(c.BP1_DESCRIPTION), esc(c.BP2_DESCRIPTION), esc(c.BP3_DESCRIPTION), esc(c.BP4_DESCRIPTION));
                if (region == original) behaviors.Add(c.Behavior);
            }
        }
        rom.Region = original;

        foreach (uint b in new uint[] { 0x00000000, 0x13FFFFFC, 0x130000AC, 0x13002250 })
            Console.WriteLine("lookup:{0:X8}\t{1}", b, esc(Quad64.Globals.getBehaviorNameEntryFromSegAddress(b).Name));

        uint[] seg15 = seg15Location();
        setSegment(0x15, seg15[0], seg15[1], false, null);
        clearSegments();
        LevelID = 0x10;
        parse(0x15, 0);

        foreach (uint b in behaviors) {
            List<Quad64.ScriptDumpCommandInfo> dump = new List<Quad64.ScriptDumpCommandInfo>();
            try {
                Quad64.src.Scripts.BehaviorScripts.parse(ref dump, b);
            } catch (Exception e) {
                Console.WriteLine("beh:{0:X8}:err\t{1}", b, e.GetType().Name);
                continue;
            }
            for (int i = 0; i < dump.Count; i++)
                Console.WriteLine("beh:{0:X8}:{1:D4}\t{2:X8}\t{3:X8}\t{4}\t{5}", b, i, dump[i].segAddress, dump[i].romAddress, hex(dump[i].data), esc(dump[i].description));
        }
    }
}
