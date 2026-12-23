// Oracle: ROM info and level selector text. orig/src/ROM.cs is compiled in unmodified and opens the ROM in all
// three byte orders; row texts are built exactly as orig/src/Forms/ROMInfoForm.cs and SelectLevelForm.cs do.
// Globals/SettingsFile are stubs holding only what ROM.cs touches, constants copied verbatim (Globals.cs needs OpenTK/WinForms).
// Rows (tab separated, first column = key):
//   info:<z64|v64|n64>:<row name>   row text
//   level:<list index>              list text, level ID (getLevelIdFromIndex), index (getLevelIndexById)
//   index:unknown                   getLevelIndexById(0x30)
using System;
using System.IO;
using System.Linq;
using Quad64;

namespace Quad64.src.JSON {
    static class SettingsFile { public static void SaveGlobalSettings(string profile) { } }
}

namespace Quad64.src {
    static class Globals {
        public static uint macro_preset_table, special_preset_table;
        public static uint[] seg02_location, seg15_location;
        public static bool needToSave;
        public static string pathToAutoLoadROM = "";
        public static uint RAMtoROM_JP = 0x80245000; // Japan
        public static uint RAMtoROM_NA = 0x80245000; // USA
        public static uint RAMtoROM_EU = 0x80240800; // Europe
        public static uint RAMtoROM_JS = 0x80248000; // Japan (Shindou)
        public static uint RAMtoROM_IQ = 0x80248000; // Chinese (IQue)
        public static uint seg02_init_JP = 0x80248934; // Japan
        public static uint seg02_init_NA = 0x80248964; // USA
        public static uint seg02_init_EU = 0x80244100; // Europe
        public static uint seg02_init_JS = 0x8024B958; // Japan (Shindou)
        public static uint seg02_init_IQ = 0x8024B968; // Chinese (IQue)
    }
}

class Oracle {
    static string esc(string s) { return s.Replace("\t", "\\t"); }

    static void info(string ext, string name, string text) {
        Console.WriteLine("info:" + ext + ":" + name + "\t" + esc(text));
    }

    static void open(string dir, string ext, byte[] data) {
        string path = Path.Combine(dir, "rom." + ext);
        File.WriteAllBytes(path, data);
        TextWriter o = Console.Out;
        Console.SetOut(TextWriter.Null);
        ROM rom = ROM.Instance;
        rom.readFile(path);
        Console.SetOut(o);
        info(ext, "File Name", rom.getROMFileName());
        info(ext, "Internal Name", rom.getInternalName());
        info(ext, "Region", rom.getRegionText());
        info(ext, "Endianness", rom.getEndianText());
        info(ext, "Size (MB)", (rom.Bytes.Length / 1024 / 1024).ToString());
    }

    static byte[] swapped(byte[] b, int width) {
        byte[] r = new byte[b.Length];
        for (int i = 0; i < b.Length; i++) r[i] = b[i / width * width + (width - 1 - i % width)];
        return r;
    }

    static void Main(string[] args) {
        byte[] z64 = File.ReadAllBytes(args[0]);
        string dir = Path.Combine(Path.GetTempPath(), "quad64-oracle-" + Guid.NewGuid());
        Directory.CreateDirectory(dir);
        try {
            open(dir, "v64", swapped(z64, 2));
            open(dir, "n64", swapped(z64, 4));
            open(dir, "z64", z64);
        } finally {
            Directory.Delete(dir, true);
        }
        ROM rom = ROM.Instance;
        int i = 0;
        foreach (var entry in rom.levelIDs) {
            Console.WriteLine("level:{0:00}\t{1}\t{2:X2}\t{3}", i, entry.Key + " (0x" + entry.Value.ToString("X2") + ")",
                rom.getLevelIdFromIndex(i), rom.getLevelIndexById(entry.Value));
            i++;
        }
        Console.WriteLine("index:unknown\t" + rom.getLevelIndexById(0x30));
    }
}
