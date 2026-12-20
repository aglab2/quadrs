// Oracle: Fast3D display lists -> models, from the ORIGINAL Quad64 code.
// orig/src/Scripts/Fast3DScripts.cs, ModelBuilder.cs, TextureFormats.cs and Viewer/ModelTexture.cs are
// compiled in verbatim. OpenTK is replaced by minimal Vector2/3/4 + GL enum stubs, ContentPipe.LoadTexture
// by a stub that only records the bitmap size, and Model3D.buildBuffers keeps only its ModelBuilder calls.
// Segment state and level script traversal are the verbatim copies from tools/oracle/geolayout. GeoScripts
// parse/CMD_* are those of tools/oracle/geolayout with the original Fast3DScripts.parse calls restored
// (builder.Offset / builder.currentScale set exactly as orig/src/Scripts/GeoScripts.cs does).
// LevelScripts CMD_1F / CMD_21 / CMD_22 behave as in orig/src/Scripts/LevelScripts.cs (CMD_22 catches
// exceptions, CMD_1F / CMD_21 do not, so an exception there fails the level).
// Fast3DScripts keeps static tempMaterial/vertices across calls; they are reset (reflection) before each
// level, i.e. every level is parsed as if it were the first one loaded after starting Quad64.
// Rows (tab separated, first column = key; <inv> = invocation index within the level):
//   <level>:<inv>         kind(A|M|D) id entrySegAddr area|- error(0|1) cmdCount cmdSha1 meshCount numTriangles fog
//   <level>:<inv>:m<idx>  texSegAddr wrapS wrapT width height rgbaSha1 vertexCount indexCount geomSha1
//   <level>:fail          1
// cmdSha1 = sha1 of "segAddress\tromAddress_safe\tcommandBytes\n" for every dumped Fast3D command.
// fog = "-" or RRGGBB:romLoc,romLoc,...
// geomSha1 = sha1 of, per final vertex, x y z u v r g b a as little-endian float32, then indices as LE uint32.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using LIBMIO0;
using OpenTK;
using Quad64;
using Quad64.src;
using Quad64.src.LevelInfo;
using Quad64.src.Scripts;

namespace OpenTK {
    struct Vector2 {
        public float X, Y;
        public Vector2(float x, float y) { X = x; Y = y; }
    }
    struct Vector3 {
        public float X, Y, Z;
        public Vector3(float x, float y, float z) { X = x; Y = y; Z = z; }
        public static Vector3 Zero { get { return new Vector3(0, 0, 0); } }
        public static Vector3 operator +(Vector3 a, Vector3 b) { a.X += b.X; a.Y += b.Y; a.Z += b.Z; return a; }
        public static Vector3 operator *(Vector3 v, float s) { v.X *= s; v.Y *= s; v.Z *= s; return v; }
    }
    struct Vector4 {
        public float X, Y, Z, W;
        public Vector4(float x, float y, float z, float w) { X = x; Y = y; Z = z; W = w; }
    }
}

namespace OpenTK.Graphics.OpenGL {
    enum All { Repeat = 0x2901, ClampToEdge = 0x812F, MirroredRepeat = 0x8370 }
}

namespace Quad64.src.LevelInfo {
    class Level { }
}

namespace Quad64 {
    class ScriptDumpCommandInfo {
        public byte[] data;
        public uint romAddress, segAddress;
        public string description;
    }

    class ContentPipe {
        public static Texture2D LoadTexture(ref System.Drawing.Bitmap bitmap) {
            return new Texture2D(0, bitmap.Width, bitmap.Height);
        }
    }

    class Model3D {
        public class MeshData {
            public int vbo, ibo, texBuf, colorBuf;
            public OpenTK.Vector3[] vertices;
            public OpenTK.Vector2[] texCoord;
            public OpenTK.Vector4[] colors;
            public uint[] indices;
            public Texture2D texture;
        }
        public uint GeoDataSegAddress { get; set; }
        public Quad64.src.Scripts.ModelBuilder builder = new Quad64.src.Scripts.ModelBuilder();
        public List<MeshData> meshes = new List<MeshData>();
        public List<List<ScriptDumpCommandInfo>> Fast3DCommands_ForDump = new List<List<ScriptDumpCommandInfo>>();
        public List<uint> geoDisplayLists = new List<uint>();

        public bool hasGeoDisplayList(uint value) {
            for (int i = 0; i < geoDisplayLists.Count; i++) {
                if (geoDisplayLists[i] == value)
                    return true;
            }
            geoDisplayLists.Add(value);
            Fast3DCommands_ForDump.Add(new List<ScriptDumpCommandInfo>());
            return false;
        }

        public void buildBuffers() {
            builder.BuildData(ref meshes);
            for (int i = 0; i < meshes.Count; i++) {
                MeshData m = meshes[i];
                m.vertices = builder.getVertices(i);
                m.texCoord = builder.getTexCoords(i);
                m.colors = builder.getColors(i);
                m.indices = builder.getIndices(i);
            }
        }
    }

    class ROM {
        static ROM instance;
        public static ROM Instance { get { if (instance == null) instance = new ROM(); return instance; } }
        public byte[] bytes;
        public uint readWordUnsigned(uint offset) {
            return (uint)(bytes[0 + offset] << 24 | bytes[1 + offset] << 16 | bytes[2 + offset] << 8 | bytes[3 + offset]);
        }
        SegBank GetSegBank(ushort seg, byte? areaID) { return Fast3DOracle.GetSegBank(seg, areaID); }
        public byte[] getSegment(ushort seg, byte? areaID) {
            return GetSegBank(seg, areaID)?.Data;
        }
        public uint getSegmentStart(ushort seg, byte? areaID) {
            SegBank segBank = GetSegBank(seg, areaID);
            if (segBank != null) return segBank.SegStart;
            else return 0;
        }
        public uint decodeSegmentAddress_safe(byte segment, uint offset, byte? areaID) {
            SegBank seg = GetSegBank(segment, areaID);
            if (seg == null) return 0xFFFFFFFF;
            if (seg.IsMIO0)
                return 0xFFFFFFFF;
            return seg.SegStart + offset;
        }
        public byte[] getDataFromSegmentAddress(uint segOffset, uint size, byte? areaID) {
            byte seg = (byte)(segOffset >> 24);
            uint off = segOffset & 0x00FFFFFF;
            if (GetSegBank(seg, areaID).Data.Length < off + size)
                return new byte[size];
            return getSubArray_safe(GetSegBank(seg, areaID).Data, off, size);
        }
        public byte[] getDataFromSegmentAddress_safe(uint segOffset, uint size, byte? areaID) {
            byte seg = (byte)(segOffset >> 24);
            uint off = segOffset & 0x00FFFFFF;
            SegBank segBank = GetSegBank(seg, areaID);
            if (segBank != null)
                return getSubArray_safe(segBank.Data, off, (long)size);
            else
                return new byte[size];
        }
        public byte[] getSubArray_safe(byte[] arr, uint offset, long size) {
            return Fast3DOracle.getSubArray_safe(arr, offset, size);
        }
    }
}

class SegBank {
    public byte[] Data = null;
    public bool IsMIO0 = false;
    public uint SegStart = 0;
}

class Fast3DOracle {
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

    internal static SegBank GetSegBank(ushort seg, byte? areaID) {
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

    internal static byte[] getSubArray_safe(byte[] arr, uint offset, long size) {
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
                    LS_CMD_1F(cmd);
                    break;
                case 0x21:
                    LS_CMD_21(cmd, curAreaID);
                    break;
                case 0x22:
                    LS_CMD_22(cmd, curAreaID);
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

    class GeoScriptNode {
        public int ID = 0;
        public GeoScriptNode parent = null;
        public Vector3 offset = Vector3.Zero;
        public bool callSwitch = false, isSwitch = false;
        public uint switchFunc = 0, switchCount = 0, switchPos = 0;
    }

    static GeoScriptNode rootNode;
    static GeoScriptNode nodeCurrent;
    static List<string> levelRows = new List<string>();
    static int invocation;
    static Level lvl = new Level();

    static Vector3 getTotalOffset() {
        Vector3 newOffset = Vector3.Zero;
        GeoScriptNode n = nodeCurrent;
        while (n.parent != null) {
            newOffset += n.offset;
            n = n.parent;
        }
        return newOffset;
    }

    static void resetNodes() {
        rootNode = new GeoScriptNode();
        nodeCurrent = rootNode;
    }

    static string hexBytes(byte[] b) {
        return BitConverter.ToString(b).Replace("-", "");
    }

    static void geoParse(ref Model3D mdl, byte seg, uint off, byte? areaID) {
        if (seg == 0) return;
        byte[] data = getSegment(seg, areaID);
        bool end = false;
        while (!end) {
            byte cmdLen = getCmdLength(data[off]);
            byte[] cmd = getSubArray_safe(data, off, cmdLen);
            switch (cmd[0]) {
                case 0x00:
                    GEO_CMD_00(ref mdl, cmd, areaID);
                    break;
                case 0x01:
                    end = true;
                    break;
                case 0x02:
                    GEO_CMD_02(ref mdl, cmd, areaID);
                    if (cmd[1] == 0x01) {
                        if (nodeCurrent.parent == null || (nodeCurrent.parent != null && nodeCurrent.parent.callSwitch == false)) {
                            if (data[off + cmdLen] != 0x02 && data[off + cmdLen] != 0x05) {
                                end = true;
                            }
                        }
                    }
                    break;
                case 0x03:
                    end = true;
                    break;
                case 0x04:
                    GEO_CMD_04();
                    break;
                case 0x05:
                    if (nodeCurrent != rootNode)
                        nodeCurrent = nodeCurrent.parent;
                    break;
                case 0x0E:
                    nodeCurrent.callSwitch = true;
                    break;
                case 0x13:
                    GEO_CMD_13(ref mdl, cmd, areaID);
                    break;
                case 0x15:
                    GEO_CMD_15(ref mdl, cmd, areaID);
                    break;
                case 0x19:
                    decodeSegmentAddress(seg, off, areaID);
                    break;
                case 0x1D:
                    GEO_CMD_1D(ref mdl, cmd);
                    break;
            }
            off += cmdLen;
        }
    }

    static uint decodeSegmentAddress(byte segment, uint offset, byte? areaID) {
        SegBank seg = GetSegBank(segment, areaID);
        if (seg.IsMIO0)
            throw new System.ArgumentException("Cannot decode segment address from MIO0 data. (decodeSegmentAddress 2)");
        return seg.SegStart + offset;
    }

    static void GEO_CMD_00(ref Model3D mdl, byte[] cmd, byte? areaID) {
        byte seg = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        geoParse(ref mdl, seg, off, areaID);
    }

    static void GEO_CMD_02(ref Model3D mdl, byte[] cmd, byte? areaID) {
        byte seg = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        geoParse(ref mdl, seg, off, areaID);
    }

    static void GEO_CMD_04() {
        GeoScriptNode newNode = new GeoScriptNode();
        newNode.ID = nodeCurrent.ID + 1;
        newNode.parent = nodeCurrent;
        nodeCurrent = newNode;
    }

    static void GEO_CMD_13(ref Model3D mdl, byte[] cmd, byte? areaID) {
        byte drawLayer = cmd[1];
        short x = (short)bytesToInt(cmd, 2, 2);
        short y = (short)bytesToInt(cmd, 4, 2);
        short z = (short)bytesToInt(cmd, 6, 2);
        uint seg_offset = bytesToInt(cmd, 8, 4);
        byte seg = (byte)(seg_offset >> 24);
        if (seg > 0x20)
            return;
        uint off = seg_offset & 0xFFFFFF;
        mdl.builder.Offset = new OpenTK.Vector3(x, y, z) + getTotalOffset();
        if (seg_offset != 0) {
            if (!mdl.hasGeoDisplayList(off)) {
                Fast3DScripts.parse(ref mdl, ref lvl, seg, off, areaID, 0);
            }
        } else {
            nodeCurrent.offset += new OpenTK.Vector3(x, y, z);
        }
    }

    static void GEO_CMD_15(ref Model3D mdl, byte[] cmd, byte? areaID) {
        byte drawLayer = cmd[1];
        byte seg = cmd[4];
        if (seg > 0x20)
            return;
        uint off = bytesToInt(cmd, 5, 3);
        mdl.builder.Offset = getTotalOffset();
        if (!mdl.hasGeoDisplayList(off)) {
            Fast3DScripts.parse(ref mdl, ref lvl, seg, off, areaID, 0);
        }
    }

    static void GEO_CMD_1D(ref Model3D mdl, byte[] cmd) {
        uint scale = bytesToInt(cmd, 4, 4);
        mdl.builder.currentScale = (float)scale / 65536.0f;
    }

    static byte getCmdLength(byte cmd) {
        switch (cmd) {
            case 0x00:
            case 0x02:
            case 0x0D:
            case 0x0E:
            case 0x11:
            case 0x12:
            case 0x14:
            case 0x15:
            case 0x16:
            case 0x18:
            case 0x19:
            case 0x1A:
            case 0x1D:
            case 0x1E:
                return 0x08;
            case 0x08:
            case 0x0A:
            case 0x13:
            case 0x1C:
                return 0x0C;
            case 0x1F:
                return 0x10;
            case 0x0F:
            case 0x10:
                return 0x14;
            default:
                return 0x04;
        }
    }

    static System.Security.Cryptography.SHA1 sha = System.Security.Cryptography.SHA1.Create();

    static string hash(byte[] d) {
        return BitConverter.ToString(sha.ComputeHash(d)).Replace("-", "").ToLower();
    }

    static string sha1Lines(List<string> rows) {
        var sb = new System.Text.StringBuilder();
        foreach (string r in rows) sb.Append(r).Append('\n');
        return hash(System.Text.Encoding.ASCII.GetBytes(sb.ToString()));
    }

    static byte[] rgba(Bitmap b) {
        var bd = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        byte[] bgra = new byte[b.Width * b.Height * 4];
        for (int y = 0; y < b.Height; y++)
            Marshal.Copy(bd.Scan0 + y * bd.Stride, bgra, y * b.Width * 4, b.Width * 4);
        b.UnlockBits(bd);
        byte[] o = new byte[bgra.Length];
        for (int i = 0; i < bgra.Length; i += 4) {
            o[i] = bgra[i + 2]; o[i + 1] = bgra[i + 1]; o[i + 2] = bgra[i]; o[i + 3] = bgra[i + 3];
        }
        return o;
    }

    static void emit(Model3D mdl, char kind, int id, uint entry, byte? areaID, bool error) {
        int inv = invocation++;
        string key = LevelID.ToString("X2") + ":" + inv.ToString("D3");
        mdl.buildBuffers();
        List<string> cmds = new List<string>();
        foreach (var list in mdl.Fast3DCommands_ForDump)
            foreach (var c in list)
                cmds.Add(c.segAddress.ToString("X8") + "\t" + c.romAddress.ToString("X8") + "\t" + hexBytes(c.data));
        ModelBuilder b = mdl.builder;
        string fog = "-";
        if (b.UsesFog) {
            fog = b.FogColor.R.ToString("X2") + b.FogColor.G.ToString("X2") + b.FogColor.B.ToString("X2") + ":"
                + string.Join(",", b.FogColor_romLocation.Select(l => l.ToString("X8")));
        }
        levelRows.Add(key + "\t" + kind + "\t" + id.ToString("X2") + "\t" + entry.ToString("X8") + "\t" + (areaID == null ? "-" : areaID.Value.ToString("X2")) + "\t" + (error ? 1 : 0)
            + "\t" + cmds.Count + "\t" + sha1Lines(cmds) + "\t" + mdl.meshes.Count + "\t" + b.numTriangles + "\t" + fog);
        for (int i = 0; i < mdl.meshes.Count; i++) {
            Model3D.MeshData m = mdl.meshes[i];
            Bitmap bmp = b.TextureImages[i];
            var geom = new List<byte>();
            for (int v = 0; v < m.vertices.Length; v++) {
                geom.AddRange(BitConverter.GetBytes(m.vertices[v].X));
                geom.AddRange(BitConverter.GetBytes(m.vertices[v].Y));
                geom.AddRange(BitConverter.GetBytes(m.vertices[v].Z));
                geom.AddRange(BitConverter.GetBytes(m.texCoord[v].X));
                geom.AddRange(BitConverter.GetBytes(m.texCoord[v].Y));
                geom.AddRange(BitConverter.GetBytes(m.colors[v].X));
                geom.AddRange(BitConverter.GetBytes(m.colors[v].Y));
                geom.AddRange(BitConverter.GetBytes(m.colors[v].Z));
                geom.AddRange(BitConverter.GetBytes(m.colors[v].W));
            }
            foreach (uint idx in m.indices) geom.AddRange(BitConverter.GetBytes(idx));
            levelRows.Add(key + ":m" + i.ToString("D3") + "\t" + b.TextureAddresses[i].ToString("X8") + "\t" + b.TexInfo[i].wrapS.ToString("X4") + "\t" + b.TexInfo[i].wrapT.ToString("X4")
                + "\t" + bmp.Width + "\t" + bmp.Height + "\t" + hash(rgba(bmp)) + "\t" + m.vertices.Length + "\t" + m.indices.Length + "\t" + hash(geom.ToArray()));
        }
    }

    static void LS_CMD_1F(byte[] cmd) {
        byte areaID = cmd[2];
        byte seg = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        Model3D mdl = new Model3D();
        resetNodes();
        mdl.GeoDataSegAddress = bytesToInt(cmd, 4, 4);
        geoParse(ref mdl, seg, off, areaID);
        emit(mdl, 'A', areaID, bytesToInt(cmd, 4, 4), areaID, false);
    }

    static void LS_CMD_21(byte[] cmd, byte? areaID) {
        byte modelID = cmd[3];
        byte seg = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        Model3D newModel = new Model3D();
        newModel.Fast3DCommands_ForDump.Add(new List<ScriptDumpCommandInfo>());
        newModel.GeoDataSegAddress = bytesToInt(cmd, 4, 4);
        if (getSegment(seg, areaID) != null)
            Fast3DScripts.parse(ref newModel, ref lvl, seg, off, areaID, 0);
        emit(newModel, 'D', modelID, bytesToInt(cmd, 4, 4), areaID, false);
    }

    static void LS_CMD_22(byte[] cmd, byte? areaID) {
        byte modelID = cmd[3];
        byte seg = cmd[4];
        uint off = bytesToInt(cmd, 5, 3);
        Model3D newModel = new Model3D();
        newModel.GeoDataSegAddress = bytesToInt(cmd, 4, 4);
        bool error = false;
        if (getSegment(seg, areaID) != null) {
            try {
                resetNodes();
                geoParse(ref newModel, seg, off, areaID);
            } catch (Exception) {
                error = true;
            }
        }
        emit(newModel, 'M', modelID, bytesToInt(cmd, 4, 4), areaID, error);
    }

    static void resetFast3DStatics() {
        Type t = typeof(Fast3DScripts);
        BindingFlags f = BindingFlags.NonPublic | BindingFlags.Static;
        t.GetField("tempMaterial", f).SetValue(null, new TempMaterial());
        FieldInfo vf = t.GetField("vertices", f);
        vf.SetValue(null, Array.CreateInstance(vf.FieldType.GetElementType(), 16));
    }

    static void Main(string[] args) {
        TextWriter outw = Console.Out;
        Console.SetOut(TextWriter.Null);
        bytes = File.ReadAllBytes(args[0]);
        Quad64.ROM.Instance.bytes = bytes;
        findAndSetSegment02();
        uint[] seg15 = seg15Location();
        setSegment(0x15, seg15[0], seg15[1], false, null);
        setSegment(0x02, seg02_location[0], seg02_location[1], isSegmentMIO0(0x02, null), seg02_isFakeMIO0, seg02_uncompressedOffset, null);
        foreach (ushort id in levelIDs) {
            clearSegments();
            resetFast3DStatics();
            LevelID = id;
            invocation = 0;
            levelRows.Clear();
            try {
                parse(0x15, 0);
            } catch (Exception) {
                levelRows.Add(id.ToString("X2") + ":fail\t1");
            }
            foreach (string row in levelRows) outw.WriteLine(row);
        }
    }
}
