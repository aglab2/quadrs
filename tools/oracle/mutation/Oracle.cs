// Oracle: ROM mutation rules from the ORIGINAL Quad64 code. Level/area/object loading is the verbatim copy
// from tools/oracle/objects (LevelScripts.cs CMD_1F/24/2E/39); CMD_26/27/28 are the verbatim copies from
// tools/oracle/warps with orig/src/LevelInfo/Warp.cs and WarpInstant.cs compiled in unmodified.
// Obj.updateROMData is orig/src/LevelInfo/Object3D.cs updateROMData verbatim, with Globals.list_selected
// passed in as `listSelected` and the special-object hide flags set as LevelScripts.CMD_2E sets them.
// ROM.writeByte/writeHalfword/writeWord are verbatim from orig/src/ROM.cs (write mask omitted).
// Every level is parsed from the pristine ROM; edits are written to separate copies of it.
// LevelScriptOracle is partial so tools/oracle/regression can reuse this code unmodified (Regression hook).
// Rows (tab separated, first column = key):
//   counts                      n_regular n_macro n_special n_warp n_painting n_instant (written, i.e. with address)
//   mutated:<O|M|S|W|P|I>       sha1 of the ROM after only that kind is edited (see mutate*) and updateROMData'd
//   mutated:all                 sha1 after every kind is edited and written, in level/area/kind/index order
//   changed:all                 number of bytes that differ from the pristine ROM in mutated:all
//   E:<O|M|S>:<lvl>:<areaIdx>:<i>  identity_hex mutated_hex: bytes updateROMData writes for the object as
//                               parsed and as mutated, with its Address forced to 0x0 so that read-only (MIO0)
//                               objects are encoded too (regular: bytes 2..24, macro 0..10, special 0..len)
//   identity                    sha1 after updateROMData on every object and warp WITHOUT editing anything
//   idiff:<addr hex8>           old new   for every byte the identity write-back changes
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
        public void writeWord(uint offset, int word) {
            bytes[offset + 0] = (byte)(word >> 24);
            bytes[offset + 1] = (byte)(word >> 16);
            bytes[offset + 2] = (byte)(word >> 8);
            bytes[offset + 3] = (byte)(word);
        }
        public void writeWord(uint offset, uint word) {
            writeWord(offset, (int)word);
        }
        public void writeHalfword(uint offset, short half) {
            bytes[offset + 0] = (byte)(half >> 8);
            bytes[offset + 1] = (byte)(half);
        }
        public void writeHalfword(uint offset, ushort word) {
            writeHalfword(offset, (short)word);
        }
        public void writeByte(uint offset, byte b) {
            bytes[offset] = b;
        }
        public Dictionary<string, ushort> levelIDs = new Dictionary<string, ushort>();
    }
}

namespace Quad64.src.LevelInfo {
    public class HexNumberTypeConverter : TypeConverter { }
    public class CustomSortedCategoryAttribute : CategoryAttribute {
        public CustomSortedCategoryAttribute(string category, ushort categoryPos, ushort totalCategories) : base(category) { }
    }
}

class SegBank {
    public byte[] Data = null;
    public bool IsMIO0 = false;
    public uint SegStart = 0;
}

class Obj {
    public enum FLAGS { ROTATION_Y = 0x10, BPARAM_1 = 0x2000, BPARAM_2 = 0x4000 }
    public string Address;
    public byte ModelID;
    public uint Behavior;
    public byte[] BP = new byte[4];
    public bool AllActs;
    public bool[] Acts = new bool[6];
    public short xPos, yPos, zPos, xRot, yRot, zRot;
    public ushort presetID;
    public uint len;
    public ulong Flags = 0;
    public byte BehaviorParameter1 { get { return BP[0]; } }
    public byte BehaviorParameter2 { get { return BP[1]; } }
    public byte BehaviorParameter3 { get { return BP[2]; } }
    public byte BehaviorParameter4 { get { return BP[3]; } }
    public bool Act1 { get { return Acts[0]; } }
    public bool Act2 { get { return Acts[1]; } }
    public bool Act3 { get { return Acts[2]; } }
    public bool Act4 { get { return Acts[3]; } }
    public bool Act5 { get { return Acts[4]; } }
    public bool Act6 { get { return Acts[5]; } }
    public void HideProperty(FLAGS flag) { Flags |= (ulong)flag; }
    private bool isHidden(FLAGS flag) { return (Flags & (ulong)flag) == (ulong)flag; }
    public uint getROMUnsignedAddress() { return uint.Parse(Address.Substring(2), System.Globalization.NumberStyles.HexNumber); }
    public uint getBehaviorAddress() { return Behavior; }
    public byte getActMask() {
        byte actMask = 0;
        if (Act1) actMask |= 0x1;
        if (Act2) actMask |= 0x2;
        if (Act3) actMask |= 0x4;
        if (Act4) actMask |= 0x8;
        if (Act5) actMask |= 0x10;
        if (Act6) actMask |= 0x20;
        return actMask;
    }
    public int writtenLength(int listSelected) {
        if (listSelected == 0) return 24;
        if (listSelected == 1) return 10;
        return isHidden(FLAGS.ROTATION_Y) ? 8 : isHidden(FLAGS.BPARAM_1) ? 10 : 12;
    }
    public Obj Clone() {
        Obj o = (Obj)MemberwiseClone();
        o.BP = (byte[])BP.Clone();
        o.Acts = (bool[])Acts.Clone();
        return o;
    }
    public void updateROMData(int listSelected) {
        if (Address.Equals("N/A")) return;
        Quad64.ROM rom = Quad64.ROM.Instance;
        uint romAddr = getROMUnsignedAddress();
        if (listSelected == 0) {
            rom.writeByte(romAddr + 2, getActMask());
            rom.writeByte(romAddr + 3, ModelID);
            rom.writeHalfword(romAddr + 4, xPos);
            rom.writeHalfword(romAddr + 6, yPos);
            rom.writeHalfword(romAddr + 8, zPos);
            rom.writeHalfword(romAddr + 10, xRot);
            rom.writeHalfword(romAddr + 12, yRot);
            rom.writeHalfword(romAddr + 14, zRot);
            rom.writeByte(romAddr + 16, BehaviorParameter1);
            rom.writeByte(romAddr + 17, BehaviorParameter2);
            rom.writeByte(romAddr + 18, BehaviorParameter3);
            rom.writeByte(romAddr + 19, BehaviorParameter4);
            rom.writeWord(romAddr + 20, getBehaviorAddress());
        } else if (listSelected == 1) {
            ushort first = (ushort)((((ushort)(yRot / 2.8125f) & 0x7F) << 9) | (presetID & 0x1FF));
            rom.writeHalfword(romAddr, first);
            rom.writeHalfword(romAddr + 2, xPos);
            rom.writeHalfword(romAddr + 4, yPos);
            rom.writeHalfword(romAddr + 6, zPos);
            rom.writeByte(romAddr + 8, BehaviorParameter1);
            rom.writeByte(romAddr + 9, BehaviorParameter2);
        } else if (listSelected == 2) {
            rom.writeHalfword(romAddr, presetID);
            rom.writeHalfword(romAddr + 2, xPos);
            rom.writeHalfword(romAddr + 4, yPos);
            rom.writeHalfword(romAddr + 6, zPos);
            if (!isHidden(FLAGS.ROTATION_Y)) {
                rom.writeHalfword(romAddr + 8, (short)(yRot / 1.40625f));
                if (!isHidden(FLAGS.BPARAM_1)) {
                    rom.writeByte(romAddr + 10, BehaviorParameter1);
                    rom.writeByte(romAddr + 11, BehaviorParameter2);
                }
            }
        }
    }
}

class Preset {
    public ushort presetID; public byte modelID; public uint behavior; public byte bp1, bp2;
    public Preset(ushort p, byte m, uint b, byte b1, byte b2) { presetID = p; modelID = m; behavior = b; bp1 = b1; bp2 = b2; }
}

class Area {
    public ushort AreaID;
    public uint GeometryLayoutPointer;
    public List<Obj> Objects = new List<Obj>();
    public List<Obj> MacroObjects = new List<Obj>();
    public List<Obj> SpecialObjects = new List<Obj>();
    public List<Warp> Warps = new List<Warp>();
    public List<Warp> PaintingWarps = new List<Warp>();
    public List<WarpInstant> InstantWarps = new List<WarpInstant>();
}

partial class LevelScriptOracle {
    static partial void Regression(string[] args, ref bool handled);

    static List<Area> Areas = new List<Area>();
    static ushort CurrentAreaID;
    static List<Preset> MacroObjectPresets = new List<Preset>();
    static List<Preset> SpecialObjectPresets_8 = new List<Preset>();
    static List<Preset> SpecialObjectPresets_10 = new List<Preset>();
    static List<Preset> SpecialObjectPresets_12 = new List<Preset>();
    static uint macro_preset_table, special_preset_table;

    static Area getCurrentArea() {
        foreach (Area a in Areas) if (a.AreaID == CurrentAreaID) return a;
        return Areas[0];
    }

    static bool isSegmentMIO0(byte seg, byte? areaID) {
        SegBank segBank = GetSegBank(seg, areaID);
        if (segBank != null) return segBank.IsMIO0;
        else return false;
    }

    static uint decodeSegmentAddress(uint segOffset, byte? areaID) {
        byte seg = (byte)(segOffset >> 24);
        if (GetSegBank(seg, areaID).IsMIO0) throw new System.ArgumentException("mio0");
        uint off = segOffset & 0x00FFFFFF;
        return GetSegBank(seg, areaID).SegStart + off;
    }

    static uint decodeSegmentAddress(byte segment, uint offset, byte? areaID) {
        SegBank seg = GetSegBank(segment, areaID);
        if (seg.IsMIO0) throw new System.ArgumentException("mio0");
        return seg.SegStart + offset;
    }

    static byte[] getDataFromSegmentAddress_safe(uint segOffset, uint size, byte? areaID) {
        byte seg = (byte)(segOffset >> 24);
        uint off = segOffset & 0x00FFFFFF;
        SegBank segBank = GetSegBank(seg, areaID);
        if (segBank != null) return getSubArray_safe(segBank.Data, off, (long)size);
        else return new byte[size];
    }

    static void AddMacroObjectEntries() {
        MacroObjectPresets.Clear();
        ushort pID = 0x1F;
        for (int i = 0; i < 366; i++) {
            uint offset = (uint)(macro_preset_table + (i * 8));
            byte modelID = bytes[offset + 5];
            uint behavior = readWordUnsigned(offset);
            byte bp1 = bytes[offset + 6];
            byte bp2 = bytes[offset + 7];
            MacroObjectPresets.Add(new Preset(pID, modelID, behavior, bp1, bp2));
            pID++;
        }
    }

    static byte[] bytes;
    static Dictionary<byte, SegBank> segData = new Dictionary<byte, SegBank>();
    static Dictionary<byte, Dictionary<byte, SegBank>> areaSegData = new Dictionary<byte, Dictionary<byte, SegBank>>();
    static ushort LevelID;
    static List<string> dump = new List<string>();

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

    static void addLSCommandToDump(byte[] cmd, byte seg, uint offset, byte? areaID) {
        uint segAddress = (uint)(seg << 24) | offset;
        uint romAddress = decodeSegmentAddress_safe(seg, offset, areaID);
        string hex = BitConverter.ToString(cmd).Replace("-", "");
        dump.Add(segAddress.ToString("X8") + "\t" + romAddress.ToString("X8") + "\t" + hex);
    }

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
                case 0x24:
                    CMD_24(cmd, seg, off, curAreaID);
                    break;
                case 0x2E:
                    CMD_2E(cmd, curAreaID);
                    break;
                case 0x39:
                    CMD_39(cmd, curAreaID);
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

    static void CMD_1F(byte[] cmd, byte[] data, ref byte? refAreaID) {
        byte areaID = cmd[2];
        refAreaID = areaID;
        setAreaSegmented0xE(areaID, data);
        Area newArea = new Area();
        newArea.AreaID = areaID;
        newArea.GeometryLayoutPointer = bytesToInt(cmd, 4, 4);
        Areas.Add(newArea);
        CurrentAreaID = areaID;
    }

    static void CMD_24(byte[] cmd, byte seg, uint off, byte? areaID) {
        Obj newObj = new Obj();
        if (isSegmentMIO0(seg, areaID)) newObj.Address = "N/A";
        else newObj.Address = "0x" + decodeSegmentAddress(seg, off, areaID).ToString("X");
        byte actMask = cmd[2];
        newObj.AllActs = (actMask == 0x1F);
        newObj.Acts[0] = ((actMask & 0x1) == 0x1);
        newObj.Acts[1] = ((actMask & 0x2) == 0x2);
        newObj.Acts[2] = ((actMask & 0x4) == 0x4);
        newObj.Acts[3] = ((actMask & 0x8) == 0x8);
        newObj.Acts[4] = ((actMask & 0x10) == 0x10);
        newObj.Acts[5] = ((actMask & 0x20) == 0x20);
        newObj.ModelID = cmd[3];
        newObj.xPos = (short)bytesToInt(cmd, 0x4, 2);
        newObj.yPos = (short)bytesToInt(cmd, 0x6, 2);
        newObj.zPos = (short)bytesToInt(cmd, 0x8, 2);
        newObj.xRot = (short)bytesToInt(cmd, 0xA, 2);
        newObj.yRot = (short)bytesToInt(cmd, 0xC, 2);
        newObj.zRot = (short)bytesToInt(cmd, 0xE, 2);
        newObj.Behavior = bytesToInt(cmd, 0x14, 4);
        newObj.BP[0] = cmd[0x10];
        newObj.BP[1] = cmd[0x11];
        newObj.BP[2] = cmd[0x12];
        newObj.BP[3] = cmd[0x13];
        getCurrentArea().Objects.Add(newObj);
    }

    static void CMD_2E(byte[] cmd, byte? areaID) {
        if (cmd.Length < 8) return;
        ushort sub_cmd = 0x40;
        byte segment = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        byte[] data = getSegment(segment, areaID);
        sub_cmd = (ushort)bytesToInt(data, (int)off, 2);
        if (data[off] != 0x00 || data[off + 1] != 0x40) return;
        uint num_verts = (ushort)bytesToInt(data, (int)off + 2, 2);
        off += 4;
        for (int i = 0; i < num_verts; i++) off += 6;
        while (sub_cmd != 0x0041) {
            sub_cmd = (ushort)bytesToInt(data, (int)off, 2);
            if (sub_cmd == 0x0041) break;
            uint num_tri = (ushort)bytesToInt(data, (int)off + 2, 2);
            uint col_len = collisionLength(sub_cmd);
            off += 4;
            for (int i = 0; i < num_tri; i++) off += col_len;
        }
        off += 2;
        bool end = false;
        while (!end) {
            sub_cmd = (ushort)bytesToInt(data, (int)off, 2);
            switch (sub_cmd) {
                case 0x0042:
                    end = true;
                    break;
                case 0x0043:
                    uint num_obj = (ushort)bytesToInt(data, (int)off + 2, 2);
                    off += 4;
                    for (int i = 0; i < num_obj; i++) {
                        ushort obj_id = (ushort)bytesToInt(data, (int)off, 2);
                        byte[] entry = getSpecialObjectEntry((byte)obj_id);
                        uint obj_len = getSpecialObjectLength(obj_id);
                        Obj newObj = new Obj();
                        if (isSegmentMIO0(segment, areaID)) newObj.Address = "N/A";
                        else newObj.Address = "0x" + decodeSegmentAddress(segment, off, areaID).ToString("X");
                        newObj.presetID = obj_id;
                        newObj.len = obj_len;
                        newObj.xPos = (short)bytesToInt(data, (int)off + 2, 2);
                        newObj.yPos = (short)bytesToInt(data, (int)off + 4, 2);
                        newObj.zPos = (short)bytesToInt(data, (int)off + 6, 2);
                        newObj.BP[0] = entry[1];
                        newObj.BP[1] = entry[2];
                        if (obj_len > 8) {
                            newObj.yRot = (short)(bytesToInt(data, (int)off + 8, 2) * 1.40625);
                            if (obj_len > 10) {
                                newObj.BP[0] = data[off + 10];
                                newObj.BP[1] = data[off + 11];
                                SpecialObjectPresets_12.Add(new Preset(obj_id, entry[3], bytesToInt(entry, 4, 4), data[off + 10], data[off + 11]));
                            } else {
                                SpecialObjectPresets_10.Add(new Preset(obj_id, entry[3], bytesToInt(entry, 4, 4), 0, 0));
                                newObj.HideProperty(Obj.FLAGS.BPARAM_1);
                                newObj.HideProperty(Obj.FLAGS.BPARAM_2);
                            }
                        } else {
                            SpecialObjectPresets_8.Add(new Preset(obj_id, entry[3], bytesToInt(entry, 4, 4), 0, 0));
                            newObj.HideProperty(Obj.FLAGS.BPARAM_1);
                            newObj.HideProperty(Obj.FLAGS.BPARAM_2);
                            newObj.HideProperty(Obj.FLAGS.ROTATION_Y);
                        }
                        newObj.ModelID = entry[3];
                        uint behavior = bytesToInt(entry, 4, 4);
                        newObj.Behavior = behavior;
                        if (behavior != 0) getCurrentArea().SpecialObjects.Add(newObj);
                        off += obj_len;
                    }
                    break;
                case 0x0044:
                    uint num_boxes = (ushort)bytesToInt(data, (int)off + 2, 2);
                    off += 4 + (num_boxes * 0xC);
                    break;
            }
        }
    }

    static byte[] getSpecialObjectEntry(byte presetID) {
        byte[] data = new byte[8];
        uint offset = special_preset_table;
        byte got = bytes[offset];
        while (got != 0xFF) {
            if (got == presetID) {
                Array.Copy(bytes, offset, data, 0, 8);
                break;
            }
            offset += 8;
            got = bytes[offset];
        }
        return data;
    }

    static uint getSpecialObjectLength(int obj) {
        if (obj > 0x64 && obj < 0x79) return 10;
        else if (obj > 0x78 && obj < 0x7E) return 8;
        else if (obj > 0x7D && obj < 0x83) return 10;
        else if (obj > 0x88 && obj < 0x8E) return 10;
        else if (obj > 0x82 && obj < 0x8A) return 12;
        else if (obj == 0x40) return 10;
        else if (obj == 0x64) return 12;
        else if (obj == 0xC0) return 8;
        else if (obj == 0xE0) return 12;
        else if (obj == 0xCD) return 12;
        else if (obj == 0x00) return 10;
        return 8;
    }

    static uint collisionLength(int type) {
        switch (type) {
            case 0x0E: case 0x24: case 0x25: case 0x27: case 0x2C: case 0x2D: case 0x40:
                return 8;
            default:
                return 6;
        }
    }

    static void CMD_39(byte[] cmd, byte? areaID) {
        if (cmd.Length < 8) return;
        uint pos = bytesToInt(cmd, 4, 4);
        byte[] data = getDataFromSegmentAddress_safe(pos, 10, null);
        getCurrentArea().MacroObjects.Clear();
        bool endList = false;
        while (!endList) {
            uint id = bytesToInt(data, 0, 2) & 0x1FF;
            if (id == 0 || id == 0x1E) break;
            Obj newObj = new Obj();
            if (isSegmentMIO0(cmd[4], areaID)) newObj.Address = "N/A";
            else newObj.Address = "0x" + decodeSegmentAddress(pos, areaID).ToString("X");
            uint table_off = (id - 0x1F) * 8;
            byte[] entryData = getSubArray_safe(bytes, macro_preset_table + table_off, 8);
            newObj.Behavior = bytesToInt(entryData, 0, 4);
            newObj.ModelID = entryData[5];
            ushort firstAndSecond = (ushort)bytesToInt(data, 0, 2);
            newObj.presetID = (ushort)(firstAndSecond & 0x1FF);
            newObj.yRot = (short)((firstAndSecond >> 9) * 2.8125);
            newObj.xPos = (short)bytesToInt(data, 2, 2);
            newObj.yPos = (short)bytesToInt(data, 4, 2);
            newObj.zPos = (short)bytesToInt(data, 6, 2);
            if (data[8] != 0) newObj.BP[0] = data[8];
            else newObj.BP[0] = entryData[6];
            if (data[9] != 0) newObj.BP[1] = data[9];
            else newObj.BP[1] = entryData[7];
            getCurrentArea().MacroObjects.Add(newObj);
            pos += 10;
            data = getDataFromSegmentAddress_safe(pos, 10, null);
        }
    }

    static void presetTables() {
        if (bytes[0x3E] == 0x45) { macro_preset_table = 0xEC7E0; special_preset_table = 0xED350; }
        else if (bytes[0x3E] == 0x50) { macro_preset_table = 0xBD590; special_preset_table = 0xBE100; }
        else if (bytes[0x3E] == 0x4A && bytes[0x3F] < 3) { macro_preset_table = 0xEB6D0; special_preset_table = 0xEC240; }
        else if (bytes[0x3E] == 0x4A) { macro_preset_table = 0xC8D60; special_preset_table = 0xC98D0; }
        else if (bytes[0x3E] == 0x00) { macro_preset_table = 0xCB220; special_preset_table = 0xCBD90; }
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

    static void mutateRegular(Obj o, int k) {
        if (k % 5 == 0) {
            o.AllActs = true;
            o.Acts[0] = true; o.Acts[1] = true; o.Acts[2] = true; o.Acts[3] = true; o.Acts[4] = true; o.Acts[5] = false;
        } else {
            byte mask = (byte)((o.getActMask() ^ (k * 7)) & 0x3F);
            for (int i = 0; i < 6; i++) o.Acts[i] = (mask & (1 << i)) != 0;
            o.AllActs = mask == 0x1F;
        }
        o.ModelID ^= 0x5A;
        o.xPos ^= 0x1234;
        o.yPos ^= unchecked((short)0x8001);
        o.zPos ^= 0x0F0F;
        o.xRot ^= 0x2222;
        o.yRot ^= 0x4444;
        o.zRot ^= 0x1111;
        o.BP[0] ^= 0x11; o.BP[1] ^= 0x22; o.BP[2] ^= 0x33; o.BP[3] ^= 0x44;
        o.Behavior ^= 0x00ABCDEF;
    }

    static void mutatePlaced(Obj o, int k) {
        o.presetID = (ushort)((o.presetID ^ (k & 0x3F)) & 0x1FF);
        o.ModelID ^= 0x5A;
        o.Behavior ^= 0x00ABCDEF;
        o.xPos ^= 0x1234;
        o.yPos ^= unchecked((short)0x8001);
        o.zPos ^= 0x0F0F;
        o.yRot = (short)(o.yRot ^ ((k % 2 == 0) ? unchecked((short)0x8123) : (short)(0x0101 + k % 97)));
        o.BP[0] ^= 0x11; o.BP[1] ^= 0x22; o.BP[2] ^= 0x33; o.BP[3] ^= 0x44;
    }

    static void mutate(Warp w) {
        w.WarpFrom_ID ^= 0xA5;
        w.WarpTo_LevelID ^= 0x3C;
        w.WarpTo_AreaID ^= 0x0F;
        w.WarpTo_WarpID ^= 0x5A;
    }

    static void mutate(WarpInstant w) {
        w.TriggerID ^= 0xA5;
        w.AreaID ^= 0x0F;
        w.TeleX ^= 0x1234;
        w.TeleY ^= unchecked((short)0x8001);
        w.TeleZ ^= 0x7F7F;
    }

    static string sha1(byte[] b) {
        return BitConverter.ToString(SHA1.Create().ComputeHash(b)).Replace("-", "").ToLower();
    }

    static Warp copy(Warp w, bool painting) {
        Warp c = new Warp(painting);
        c.Address = w.Address; c.WarpFrom_ID = w.WarpFrom_ID; c.WarpTo_LevelID = w.WarpTo_LevelID;
        c.WarpTo_AreaID = w.WarpTo_AreaID; c.WarpTo_WarpID = w.WarpTo_WarpID;
        return c;
    }

    static WarpInstant copy(WarpInstant w) {
        WarpInstant c = new WarpInstant();
        c.Address = w.Address; c.TriggerID = w.TriggerID; c.AreaID = w.AreaID;
        c.TeleX = w.TeleX; c.TeleY = w.TeleY; c.TeleZ = w.TeleZ;
        return c;
    }

    static string encode(Obj o, int l) {
        Quad64.ROM rom = Quad64.ROM.Instance;
        byte[] saved = rom.bytes;
        rom.bytes = new byte[24];
        Obj c = o.Clone();
        c.Address = "0x0";
        c.updateROMData(l);
        int from = l == 0 ? 2 : 0;
        string hex = BitConverter.ToString(rom.bytes, from, o.writtenLength(l) - from).Replace("-", "");
        rom.bytes = saved;
        return hex;
    }

    static string[] kinds = { "O", "M", "S", "W", "P", "I" };

    static void Main(string[] args) {
        bool handled = false;
        Regression(args, ref handled);
        if (handled) return;
        bytes = File.ReadAllBytes(args[0]);
        presetTables();
        uint[] seg15 = seg15Location();
        setSegment(0x15, seg15[0], seg15[1], false, null);
        Dictionary<string, byte[]> roms = new Dictionary<string, byte[]>();
        foreach (string kind in kinds) roms[kind] = (byte[])bytes.Clone();
        byte[] all = (byte[])bytes.Clone();
        byte[] identity = (byte[])bytes.Clone();
        int[] counter = new int[6];
        int[] written = new int[6];
        Quad64.ROM rom = Quad64.ROM.Instance;
        List<string> enc = new List<string>();
        foreach (ushort id in levelIDs) {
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
            for (int ai = 0; ai < Areas.Count; ai++) {
                Area a = Areas[ai];
                List<Obj>[] lists = { a.Objects, a.MacroObjects, a.SpecialObjects };
                for (int l = 0; l < 3; l++) {
                    for (int oi = 0; oi < lists[l].Count; oi++) {
                        Obj o = lists[l][oi];
                        if (o.Address != "N/A") written[l]++;
                        rom.bytes = identity;
                        o.updateROMData(l);
                        Obj m = o.Clone();
                        if (l == 0) mutateRegular(m, counter[l]); else mutatePlaced(m, counter[l]);
                        counter[l]++;
                        rom.bytes = roms[kinds[l]];
                        m.updateROMData(l);
                        rom.bytes = all;
                        m.updateROMData(l);
                        enc.Add(string.Format("E:{0}:{1:X2}:{2}:{3}\t{4}\t{5}", kinds[l], id, ai, oi, encode(o, l), encode(m, l)));
                    }
                }
                for (int p = 0; p < 2; p++) {
                    foreach (Warp w in p == 0 ? a.Warps : a.PaintingWarps) {
                        if (w.Address != "N/A") written[3 + p]++;
                        rom.bytes = identity;
                        w.updateROMData();
                        Warp m = copy(w, p == 1);
                        mutate(m);
                        rom.bytes = roms[kinds[3 + p]];
                        m.updateROMData();
                        rom.bytes = all;
                        m.updateROMData();
                    }
                }
                foreach (WarpInstant w in a.InstantWarps) {
                    if (w.Address != "N/A") written[5]++;
                    rom.bytes = identity;
                    w.updateROMData();
                    WarpInstant m = copy(w);
                    mutate(m);
                    rom.bytes = roms["I"];
                    m.updateROMData();
                    rom.bytes = all;
                    m.updateROMData();
                }
            }
        }
        Console.WriteLine("counts\t" + string.Join("\t", written));
        foreach (string kind in kinds) Console.WriteLine("mutated:" + kind + "\t" + sha1(roms[kind]));
        Console.WriteLine("mutated:all\t" + sha1(all));
        int changed = 0;
        for (int i = 0; i < bytes.Length; i++) if (all[i] != bytes[i]) changed++;
        Console.WriteLine("changed:all\t" + changed);
        Console.WriteLine("identity\t" + sha1(identity));
        foreach (string e in enc) Console.WriteLine(e);
        for (int i = 0; i < bytes.Length; i++)
            if (identity[i] != bytes[i]) Console.WriteLine("idiff:{0:X8}\t{1:X2}\t{2:X2}", i, bytes[i], identity[i]);
    }
}
