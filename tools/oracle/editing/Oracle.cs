// Oracle: object names, level combo list, preset lists, combo/preset replacement and collision (tickets 19, 23).
// A partial of LevelScriptOracle from tools/oracle/mutation/Oracle.cs (level loading, updateROMData). The JSON
// loaders from orig/src/JSON are compiled in unmodified. Copied verbatim here: Object3D.getObjectComboName,
// Level.AddObjectCombos/sortAndAddNoModelEntries/getObjectComboFromData, SelectComboPreset list texts,
// MainForm.replaceObject/replaceMacroObject/replaceSpecialObject, LevelScripts.CMD_2E collision walk and
// CollisionMap.dropToGround. Level.ModelIDs is rebuilt from the executed 0x21/0x22 commands (id -> address).
// Rows (tab separated, first column = key):
//   name:<lvl>:<area>:<O|M|S>:<i>  getObjectComboName
//   combo:<lvl>:<n>                name modelID address behavior      (LevelObjectCombos, ordinal order)
//   macro:<lvl>:<n>                macro preset list text
//   special<8|10|12>:<lvl>:<n>     special preset list text
//   col:<lvl>:<area>               vertices triangleLists triangles sha1(short x y z ..., then per list count and uint indices, big endian)
//   drop:<lvl>:<area>:<O|M|S>:<i>  dropToGround(object position)
//   replaced:O                     sha1 of the ROM after replacing EVERY writable regular object with the k-th choice (k = running count % choices)
//   encoded:<O|M|S>                count and sha1 of updateROMData output (24 bytes at address 0 of a zeroed buffer) for the same
//                                  replacements on EVERY object, read-only ones included (vanilla macro/special objects are all in MIO0 data)
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using Quad64.src.JSON;

namespace Quad64 {
    class Globals {
        public static List<ObjectComboEntry> objectComboEntries = new List<ObjectComboEntry>();
        public static List<BehaviorNameEntry> behaviorNameEntries = new List<BehaviorNameEntry>();
        public static BehaviorNameEntry getBehaviorNameEntryFromSegAddress(uint address) {
            foreach (BehaviorNameEntry entry in behaviorNameEntries) if (entry.Behavior == address) return entry;
            BehaviorNameEntry new_bne = new BehaviorNameEntry("Undefined Behavior", address);
            behaviorNameEntries.Add(new_bne);
            return behaviorNameEntries[behaviorNameEntries.Count - 1];
        }
    }
}

struct Vec3 { public float X, Y, Z; public Vec3(float x, float y, float z) { X = x; Y = y; Z = z; } }

class CollisionMap {
    public List<Vec3> vertices = new List<Vec3>();
    public List<List<uint>> triangles = new List<List<uint>>();

    public static float barryCentric(Vec3 p1, Vec3 p2, Vec3 p3, Vec3 pos) {
        float det = (p2.Z - p3.Z) * (p1.X - p3.X) + (p3.X - p2.X) * (p1.Z - p3.Z);
        float l1 = ((p2.Z - p3.Z) * (pos.X - p3.X) + (p3.X - p2.X) * (pos.Z - p3.Z)) / det;
        float l2 = ((p3.Z - p1.Z) * (pos.X - p3.X) + (p1.X - p3.X) * (pos.Z - p3.Z)) / det;
        float l3 = 1.0f - l1 - l2;
        return l1 * p1.Y + l2 * p2.Y + l3 * p3.Y;
    }

    public static bool PointInTriangle(Vec3 p, Vec3 p0, Vec3 p1, Vec3 p2) {
        var s = p0.Z * p2.X - p0.X * p2.Z + (p2.Z - p0.Z) * p.X + (p0.X - p2.X) * p.Z;
        var t = p0.X * p1.Z - p0.Z * p1.X + (p0.Z - p1.Z) * p.X + (p1.X - p0.X) * p.Z;
        if ((s < 0) != (t < 0)) return false;
        var A = -p1.Z * p2.X + p0.Z * (p2.X - p1.X) + p0.X * (p1.Z - p2.Z) + p1.X * p2.Z;
        if (A < 0.0) { s = -s; t = -t; A = -A; }
        return s > 0 && t > 0 && (s + t) <= A;
    }

    public short dropToGround(Vec3 pos) {
        List<float> found = new List<float>();
        foreach (List<uint> list in triangles) {
            for (int j = 0; j < list.Count; j += 3) {
                int index1 = (int)list[j + 0], index2 = (int)list[j + 1], index3 = (int)list[j + 2];
                int numVertices = vertices.Count;
                if (index1 >= numVertices || index2 >= numVertices || index3 >= numVertices) continue;
                Vec3 a = vertices[index1], b = vertices[index2], c = vertices[index3];
                if (PointInTriangle(pos, a, b, c)) found.Add(barryCentric(a, b, c, pos));
            }
        }
        if (found.Count == 0) return (short)pos.Y;
        int closest_index = 0;
        float closest_abs = 9999999.0f;
        for (int i = 0; i < found.Count; i++) {
            float abs = Math.Abs(pos.Y - found[i]);
            if (abs < closest_abs) { closest_abs = abs; closest_index = i; }
        }
        return (short)found[closest_index];
    }
}

partial class LevelScriptOracle {
    static Dictionary<ushort, uint> ModelIDs = new Dictionary<ushort, uint>();
    static List<ObjectComboEntry> LevelObjectCombos = new List<ObjectComboEntry>();

    static void edLoad(ushort id) {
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
        ModelIDs.Clear();
        LevelObjectCombos.Clear();
        foreach (string line in dump) {
            string hex = line.Split('\t')[2];
            if (!hex.StartsWith("21") && !hex.StartsWith("22")) continue;
            byte modelId = Convert.ToByte(hex.Substring(6, 2), 16);
            uint modelSegAddress = Convert.ToUInt32(hex.Substring(8, 8), 16);
            foreach (ObjectComboEntry oce in Quad64.Globals.objectComboEntries)
                if (oce.ModelID == modelId && oce.ModelSegmentAddress == modelSegAddress) LevelObjectCombos.Add(oce);
            ModelIDs[modelId] = modelSegAddress;
        }
        foreach (ObjectComboEntry oce in Quad64.Globals.objectComboEntries)
            if (oce.ModelID == 0x00) LevelObjectCombos.Add(oce);
        LevelObjectCombos = LevelObjectCombos.OrderBy(x => x.Name, StringComparer.Ordinal).ThenBy(x => x.ModelID).ThenBy(x => x.ModelSegmentAddress).ThenBy(x => x.Behavior).ToList();
    }

    static string getObjectComboName(Obj o) {
        uint modelSegmentAddress = 0;
        foreach (ObjectComboEntry entry in Quad64.Globals.objectComboEntries) {
            modelSegmentAddress = 0;
            if (ModelIDs.ContainsKey(o.ModelID)) modelSegmentAddress = ModelIDs[o.ModelID];
            if (entry.ModelID == o.ModelID && entry.Behavior == o.Behavior && entry.ModelSegmentAddress == modelSegmentAddress) return entry.Name;
        }
        return "Undefined Combo (0x" + o.ModelID.ToString("X2") + ", 0x" + o.Behavior.ToString("X8") + ")";
    }

    static ObjectComboEntry getObjectComboFromData(byte modelID, uint modelAddress, uint behavior) {
        foreach (ObjectComboEntry oce in LevelObjectCombos)
            if (oce.ModelID == modelID && oce.ModelSegmentAddress == modelAddress && oce.Behavior == behavior) return oce;
        return null;
    }

    static List<KeyValuePair<string, Preset>> macroList() {
        var r = new List<KeyValuePair<string, Preset>>();
        foreach (Preset entry in MacroObjectPresets) {
            if (!ModelIDs.ContainsKey(entry.modelID)) continue;
            ObjectComboEntry oce = getObjectComboFromData(entry.modelID, ModelIDs[entry.modelID], entry.behavior);
            if (oce == null) continue;
            string displayName = "(" + entry.presetID.ToString() + ") " + oce.Name;
            displayName += " {" + entry.bp1;
            displayName += ", " + entry.bp2 + "}";
            r.Add(new KeyValuePair<string, Preset>(displayName, entry));
        }
        return r;
    }

    static List<KeyValuePair<string, Preset>> specialList(List<Preset> list) {
        var r = new List<KeyValuePair<string, Preset>>();
        List<ushort> presetsTaken = new List<ushort>();
        foreach (Preset entry in list) {
            if (presetsTaken.Contains(entry.presetID)) continue;
            if (ModelIDs.ContainsKey(entry.modelID)) {
                ObjectComboEntry oce = getObjectComboFromData(entry.modelID, ModelIDs[entry.modelID], entry.behavior);
                if (oce != null) r.Add(new KeyValuePair<string, Preset>("(" + entry.presetID + ") " + oce.Name, entry));
            }
            presetsTaken.Add(entry.presetID);
        }
        return r;
    }

    static Dictionary<ushort, CollisionMap> collisions() {
        var r = new Dictionary<ushort, CollisionMap>();
        ushort current = 1;
        foreach (string line in dump) {
            string hex = line.Split('\t')[2];
            if (hex.StartsWith("1F")) { current = Convert.ToByte(hex.Substring(4, 2), 16); }
            if (!hex.StartsWith("2E") || hex.Length < 16) continue;
            ushort key = Areas.Any(a => a.AreaID == current) ? current : Areas[0].AreaID;
            if (!r.ContainsKey(key)) r[key] = new CollisionMap();
            CollisionMap cmap = r[key];
            byte segment = Convert.ToByte(hex.Substring(8, 2), 16);
            uint off = Convert.ToUInt32(hex.Substring(10, 6), 16);
            byte[] data = getSegment(segment, (byte)current);
            if (data[off] != 0x00 || data[off + 1] != 0x40) continue;
            uint num_verts = (ushort)bytesToInt(data, (int)off + 2, 2);
            off += 4;
            for (int i = 0; i < num_verts; i++) {
                short x = (short)bytesToInt(data, (int)off + 0, 2);
                short y = (short)bytesToInt(data, (int)off + 2, 2);
                short z = (short)bytesToInt(data, (int)off + 4, 2);
                cmap.vertices.Add(new Vec3(x, y, z));
                off += 6;
            }
            ushort sub_cmd = 0x40;
            while (sub_cmd != 0x0041) {
                sub_cmd = (ushort)bytesToInt(data, (int)off, 2);
                if (sub_cmd == 0x0041) break;
                cmap.triangles.Add(new List<uint>());
                uint num_tri = (ushort)bytesToInt(data, (int)off + 2, 2);
                uint col_len = collisionLength(sub_cmd);
                off += 4;
                for (int i = 0; i < num_tri; i++) {
                    for (int k = 0; k < 3; k++) cmap.triangles[cmap.triangles.Count - 1].Add(bytesToInt(data, (int)off + k * 2, 2));
                    off += col_len;
                }
            }
        }
        return r;
    }

    static string colSha(CollisionMap c) {
        List<byte> b = new List<byte>();
        foreach (Vec3 v in c.vertices) foreach (float f in new[] { v.X, v.Y, v.Z }) { short s = (short)f; b.Add((byte)(s >> 8)); b.Add((byte)s); }
        foreach (List<uint> l in c.triangles) {
            uint n = (uint)l.Count / 3;
            foreach (uint u in new[] { n }.Concat(l)) { b.Add((byte)(u >> 24)); b.Add((byte)(u >> 16)); b.Add((byte)(u >> 8)); b.Add((byte)u); }
        }
        return sha1(b.ToArray());
    }

    static bool replace(Obj o, int kind, int k) {
        if (kind == 0) {
            ObjectComboEntry c = LevelObjectCombos[k % LevelObjectCombos.Count];
            o.ModelID = c.ModelID;
            o.Behavior = c.Behavior;
            o.BP = new byte[4];
            o.Acts = new[] { true, true, true, true, true, false };
            o.AllActs = true;
        } else {
            var list = kind == 1 ? macroList() : specialList(o.len == 8 ? SpecialObjectPresets_8 : o.len == 10 ? SpecialObjectPresets_10 : SpecialObjectPresets_12);
            if (list.Count == 0) return false;
            Preset p = list[k % list.Count].Value;
            o.ModelID = p.modelID;
            o.presetID = p.presetID;
            o.Behavior = p.behavior;
            o.BP[0] = p.bp1;
            o.BP[1] = p.bp2;
        }
        return true;
    }

    static byte[] writeTo(byte[] rom, Obj o, int kind) {
        Quad64.ROM.Instance.bytes = rom;
        o.updateROMData(kind);
        return rom;
    }

    static partial void Regression(string[] args, ref bool handled) {
        if (args.Length < 2 || Path.GetFileName(args[1].TrimEnd('/')) != "editing") return;
        handled = true;
        string newtonsoft = Path.Combine(args[1], "../../../orig/packages/Newtonsoft.Json.13.0.1/lib/net45/Newtonsoft.Json.dll");
        AppDomain.CurrentDomain.AssemblyResolve += (s, e) =>
            e.Name.StartsWith("Newtonsoft.Json") ? Assembly.LoadFrom(newtonsoft) : null;
        edRun(args);
    }

    static void edRun(string[] args) {
        string data = Path.Combine(args[1], "../../../orig/data");
        BehaviorNameFile.parseBehaviorNames(Path.Combine(data, "BehaviorNames.json"));
        ModelComboFile.parseObjectCombos(Path.Combine(data, "ObjectCombos_NA.json"));
        bytes = File.ReadAllBytes(args[0]);
        presetTables();
        uint[] seg15 = seg15Location();
        setSegment(0x15, seg15[0], seg15[1], false, null);
        byte[] edited = (byte[])bytes.Clone();
        List<byte>[] encoded = { new List<byte>(), new List<byte>(), new List<byte>() };
        int[] count = new int[3];
        foreach (ushort id in levelIDs) {
            edLoad(id);
            for (int n = 0; n < LevelObjectCombos.Count; n++) {
                ObjectComboEntry c = LevelObjectCombos[n];
                Console.WriteLine("combo:{0:X2}:{1:000}\t{2}\t{3:X2}\t{4:X8}\t{5:X8}", id, n, c.Name, c.ModelID, c.ModelSegmentAddress, c.Behavior);
            }
            var lists = new[] {
                new { key = "macro", items = macroList() },
                new { key = "special8", items = specialList(SpecialObjectPresets_8) },
                new { key = "special10", items = specialList(SpecialObjectPresets_10) },
                new { key = "special12", items = specialList(SpecialObjectPresets_12) },
            };
            foreach (var l in lists)
                for (int n = 0; n < l.items.Count; n++) Console.WriteLine("{0}:{1:X2}:{2:000}\t{3}", l.key, id, n, l.items[n].Key);
            var cols = collisions();
            foreach (Area a in Areas) {
                CollisionMap c = cols.ContainsKey(a.AreaID) ? cols[a.AreaID] : new CollisionMap();
                Console.WriteLine("col:{0:X2}:{1:X2}\t{2}\t{3}\t{4}\t{5}", id, a.AreaID, c.vertices.Count, c.triangles.Count, c.triangles.Sum(t => t.Count / 3), colSha(c));
                List<Obj>[] objs = { a.Objects, a.MacroObjects, a.SpecialObjects };
                for (int l = 0; l < 3; l++)
                    for (int i = 0; i < objs[l].Count; i++) {
                        Obj o = objs[l][i];
                        string key = string.Format("{0:X2}:{1:X2}:{2}:{3}", id, a.AreaID, kinds[l], i);
                        Console.WriteLine("name:{0}\t{1}", key, getObjectComboName(o));
                        Console.WriteLine("drop:{0}\t{1}", key, c.dropToGround(new Vec3(o.xPos, o.yPos, o.zPos)));
                        Obj e = o.Clone();
                        if (!replace(e, l, count[l])) continue;
                        count[l]++;
                        if (l == 0 && e.Address != "N/A") writeTo(edited, e, l);
                        e.Address = "0x0";
                        encoded[l].AddRange(writeTo(new byte[24], e, l));
                    }
            }
        }
        Console.WriteLine("replaced:O\t{0}", sha1(edited));
        for (int l = 0; l < 3; l++) Console.WriteLine("encoded:{0}\t{1}\t{2}", kinds[l], count[l], sha1(encoded[l].ToArray()));
    }
}
