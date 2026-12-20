// Oracle: runs the ORIGINAL Quad64 level loading (orig/src/Scripts/LevelScripts.cs parse loop with
// CMD_1F/CMD_24/CMD_2E/CMD_39, orig/src/LevelInfo/Level.cs Area/Level/getCurrentArea/AddMacroObjectEntries,
// orig/src/LevelInfo/Object3D.cs field semantics) over every level and prints every area and object:
//   <level:hex2>                 area_count current_area_id(after MainForm.switchLevel)
//   <level>:<area:hex2>@<idx>    geo_layout n_objects n_macro n_special
//   <level>:<areaIdx>:O:<i>      address model behavior bp1..bp4 all_acts act_mask x y z rx ry rz
//   <level>:<areaIdx>:M:<i>      address preset model behavior bp1 bp2 x y z ry
//   <level>:<areaIdx>:S:<i>      address preset len model behavior bp1 bp2 x y z ry
//   <level>:P<8|10|12>:<i>       preset model behavior bp1 bp2   (Level.SpecialObjectPresets_*)
//   MP:<i>                       preset model behavior bp1 bp2   (Level.MacroObjectPresets)
// The original classes pull in OpenTK/WinForms (Area, GeoScripts, Model3D, CollisionMap), so the logic is
// copied verbatim below; geometry/collision side effects (which never touch objects or segments) are
// dropped. Segment 0x02 is not loaded: no object path reads it.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using LIBMIO0;

class SegBank {
    public byte[] Data = null;
    public bool IsMIO0 = false;
    public uint SegStart = 0;
}

class Obj {
    public string Address;
    public byte ModelID;
    public uint Behavior;
    public byte[] BP = new byte[4];
    public bool AllActs;
    public bool[] Acts = new bool[6];
    public short xPos, yPos, zPos, xRot, yRot, zRot;
    public ushort presetID;
    public uint len;
    public byte getActMask() {
        byte actMask = 0;
        for (int i = 0; i < 6; i++) if (Acts[i]) actMask |= (byte)(1 << i);
        return actMask;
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
}

class LevelScriptOracle {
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
                            }
                        } else {
                            SpecialObjectPresets_8.Add(new Preset(obj_id, entry[3], bytesToInt(entry, 4, 4), 0, 0));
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

    static string addr(Obj o) {
        return o.Address == "N/A" ? "N/A" : uint.Parse(o.Address.Substring(2), System.Globalization.NumberStyles.HexNumber).ToString("X8");
    }

    static string presetRow(Preset p) {
        return string.Format("{0:X4}\t{1:X2}\t{2:X8}\t{3:X2}\t{4:X2}", p.presetID, p.modelID, p.behavior, p.bp1, p.bp2);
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

    static void Main(string[] args) {
        bytes = File.ReadAllBytes(args[0]);
        presetTables();
        uint[] seg15 = seg15Location();
        setSegment(0x15, seg15[0], seg15[1], false, null);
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
            if (Areas.Count > 0) CurrentAreaID = Areas[0].AreaID;
            Console.WriteLine("{0:X2}\t{1}\t{2:X2}", id, Areas.Count, CurrentAreaID);
            for (int a = 0; a < Areas.Count; a++) {
                Area ar = Areas[a];
                Console.WriteLine("{0:X2}:{1}\t{2:X2}\t{3:X8}\t{4}\t{5}\t{6}", id, a, ar.AreaID, ar.GeometryLayoutPointer, ar.Objects.Count, ar.MacroObjects.Count, ar.SpecialObjects.Count);
                for (int i = 0; i < ar.Objects.Count; i++) {
                    Obj o = ar.Objects[i];
                    Console.WriteLine("{0:X2}:{1}:O:{2}\t{3}\t{4:X2}\t{5:X8}\t{6:X2}\t{7:X2}\t{8:X2}\t{9:X2}\t{10}\t{11:X2}\t{12}\t{13}\t{14}\t{15}\t{16}\t{17}",
                        id, a, i, addr(o), o.ModelID, o.Behavior, o.BP[0], o.BP[1], o.BP[2], o.BP[3], o.AllActs ? 1 : 0, o.getActMask(),
                        o.xPos, o.yPos, o.zPos, o.xRot, o.yRot, o.zRot);
                }
                for (int i = 0; i < ar.MacroObjects.Count; i++) {
                    Obj o = ar.MacroObjects[i];
                    Console.WriteLine("{0:X2}:{1}:M:{2}\t{3}\t{4:X4}\t{5:X2}\t{6:X8}\t{7:X2}\t{8:X2}\t{9}\t{10}\t{11}\t{12}",
                        id, a, i, addr(o), o.presetID, o.ModelID, o.Behavior, o.BP[0], o.BP[1], o.xPos, o.yPos, o.zPos, o.yRot);
                }
                for (int i = 0; i < ar.SpecialObjects.Count; i++) {
                    Obj o = ar.SpecialObjects[i];
                    Console.WriteLine("{0:X2}:{1}:S:{2}\t{3}\t{4:X4}\t{5}\t{6:X2}\t{7:X8}\t{8:X2}\t{9:X2}\t{10}\t{11}\t{12}\t{13}",
                        id, a, i, addr(o), o.presetID, o.len, o.ModelID, o.Behavior, o.BP[0], o.BP[1], o.xPos, o.yPos, o.zPos, o.yRot);
                }
            }
            for (int i = 0; i < SpecialObjectPresets_8.Count; i++) Console.WriteLine("{0:X2}:P8:{1}\t{2}", id, i, presetRow(SpecialObjectPresets_8[i]));
            for (int i = 0; i < SpecialObjectPresets_10.Count; i++) Console.WriteLine("{0:X2}:P10:{1}\t{2}", id, i, presetRow(SpecialObjectPresets_10[i]));
            for (int i = 0; i < SpecialObjectPresets_12.Count; i++) Console.WriteLine("{0:X2}:P12:{1}\t{2}", id, i, presetRow(SpecialObjectPresets_12[i]));
        }
        for (int i = 0; i < MacroObjectPresets.Count; i++) Console.WriteLine("MP:{0}\t{1}", i, presetRow(MacroObjectPresets[i]));
    }
}
