// Oracle: the ORIGINAL texture editor form. TextureEditor.cs, its Designer and every TextureEditorComponents
// file are compiled in verbatim together with ROM, Level, LevelScripts, GeoScripts, Fast3DScripts, ... (see
// sources.txt); only WinForms, the RadioButtonWithInfo property bag and the GL viewer classes are replaced (Stubs.cs). The form is driven like a user
// would: click a category, click a texture button, press Import with a file dialog that returns a PNG.
// Levels are loaded as MainForm.switchLevel does, with the Fast3DScripts statics reset first (see ../fast3d).
// ROM variants (Rust rebuilds them and checks rom:<v>):
//   us   the input ROM
//   ext  like an extended ROM: every MIO0 file loaded by an 18/1A 0C 00 <seg <= 0x20> command found at a 4-aligned
//        offset is appended from 0x800000 on as a fake MIO0 (all layout bits set, 2 zero bytes at the compressed
//        offset, raw data at compressed offset + 2, padded to 16 bytes) and the command retargeted. Segment 0x02
//        is loaded by ASM code and stays compressed. The ROM is zero padded to a multiple of 4 MiB.
// Rows (tab separated, first column = key):
//   rom:<v>                          sha1
//   list:<v>:<lvl>:<all|level|models|objects>  count sha1(one "segAddr romAddr format WxH rgbaSha1\n" per button)
//   tex:<v>:<lvl>:<cat>:<i>          the same columns for BoB (0x09)
//   other:<v>:<lvl>:<block>:<i>      blockName name segAddr romAddr format WxH rgbaSha1
//   sky:<v>:<lvl>:<area>             address idOrColor isCake romLocation usesFog fogLocations texWxH|- texRom rgbaSha1
//   import:<v>:<lvl>:<segAddr>       romSha1 | refused message    (first texture of every format in the level)
//   otherimport:<v>:<lvl>:<block>:<i>  romSha1 | refused message  (first texture of every format/seg in each block)
//   skyimport:<v>:<lvl>:<area>       romSha1
//   skycolor:<v>:<lvl>:<area>        romSha1 after "Use solid color" and RGB 3,17,30 | fogSha1 after closing the form too
//   skytexture:<v>:<lvl>:<area>      romSha1 after switching to solid RGB 3,17,30 and back to "Use texture"
// The imported PNG has the size of the texture and pixel(x,y) = (x*7+y*3, x*5+y*11, x*13+y, 255) mod 256,
// except (x+y)%5 == 0 which is transparent black.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.Serialization;
using System.Text;
using System.Windows.Forms;
using LIBMIO0;
using Quad64;
using Quad64.Scripts;
using Quad64.src.Forms;
using Quad64.src.Forms.TextureEditorComponents;
using Quad64.src.LevelInfo;
using Quad64.src.Scripts;

static class Program {
    static void Main(string[] args) {
        string root = Path.GetFullPath(Path.Combine(args[1], "../../../orig"));
        string rom = Path.GetFullPath(args[0]);
        AppDomain.CurrentDomain.AssemblyResolve += (s, e) => {
            string n = new AssemblyName(e.Name).Name;
            string rel = n == "OpenTK" ? "OpenTK.3.0.1/lib/net20/OpenTK.dll" : n == "Newtonsoft.Json" ? "Newtonsoft.Json.13.0.1/lib/net45/Newtonsoft.Json.dll" : null;
            return rel == null ? null : Assembly.LoadFrom(Path.Combine(root, "packages", rel));
        };
        Directory.SetCurrentDirectory(root);
        new TexturesOracle().Run(rom);
    }
}

class TexturesOracle {
    const BindingFlags F = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Instance | BindingFlags.Static;
    static readonly System.Security.Cryptography.SHA1 sha = System.Security.Cryptography.SHA1.Create();
    static readonly string[] cats = { "all", "level", "models", "objects" };
    static readonly string[] catButtons = { "lt_rb_all", "lt_rb_level", "lt_rb_models", "lt_rb_objects" };
    TextWriter outw;
    string tmp, v;
    byte[] pristine;
    Level level;

    static string Hash(byte[] d) { return BitConverter.ToString(sha.ComputeHash(d)).Replace("-", "").ToLower(); }

    public static byte[] Rgba(Bitmap b) {
        var bd = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        byte[] p = new byte[b.Width * b.Height * 4];
        for (int y = 0; y < b.Height; y++) Marshal.Copy(bd.Scan0 + y * bd.Stride, p, y * b.Width * 4, b.Width * 4);
        b.UnlockBits(bd);
        for (int i = 0; i < p.Length; i += 4) { byte t = p[i]; p[i] = p[i + 2]; p[i + 2] = t; }
        return p;
    }

    static T Get<T>(object o, string f) { return (T)o.GetType().GetField(f, F).GetValue(o); }
    static void Call(object o, string m, params object[] a) {
        try { o.GetType().GetMethod(m, F, null, a.Select(x => x == null ? typeof(object) : x.GetType()).ToArray(), null).Invoke(o, a); }
        catch (TargetInvocationException e) { throw e.InnerException; }
    }
    static void Call0(object o, string m, int n) {
        MethodInfo mi = o.GetType().GetMethods(F).First(x => x.Name == m && x.GetParameters().Length == n);
        try { mi.Invoke(o, new object[n]); }
        catch (TargetInvocationException e) { throw e.InnerException; }
    }
    static string Last(string s) { return s.Substring(s.LastIndexOf(' ') + 1); }

    static uint W(byte[] b, int o) { return (uint)(b[o] << 24 | b[o + 1] << 16 | b[o + 2] << 8 | b[o + 3]); }
    static void P(byte[] b, int o, uint x) { b[o] = (byte)(x >> 24); b[o + 1] = (byte)(x >> 16); b[o + 2] = (byte)(x >> 8); b[o + 3] = (byte)x; }

    static byte[] Extend(byte[] us) {
        byte[] head = (byte[])us.Clone();
        var tail = new List<byte>();
        var moved = new Dictionary<uint, uint[]>();
        for (int i = 0; i + 12 <= us.Length; i += 4) {
            if ((us[i] != 0x18 && us[i] != 0x1A) || us[i + 1] != 0x0C || us[i + 2] != 0 || us[i + 3] > 0x20) continue;
            uint start = W(us, i + 4), end = W(us, i + 8);
            if (start >= end || end > us.Length || W(us, (int)start) != 0x4D494F30) continue;
            if (!moved.ContainsKey(start)) {
                byte[] raw = MIO0.mio0_decode(us.Skip((int)start).Take((int)(end - start)).ToArray());
                int comp = 0x10 + (raw.Length + 31) / 32 * 4;
                byte[] f = new byte[(comp + 2 + raw.Length + 15) / 16 * 16];
                P(f, 0, 0x4D494F30); P(f, 4, (uint)raw.Length); P(f, 8, (uint)comp); P(f, 12, (uint)comp + 2);
                for (int k = 0x10; k < comp; k++) f[k] = 0xFF;
                Array.Copy(raw, 0, f, comp + 2, raw.Length);
                uint at = (uint)(us.Length + tail.Count);
                tail.AddRange(f);
                moved[start] = new[] { at, at + (uint)f.Length };
            }
            P(head, i + 4, moved[start][0]);
            P(head, i + 8, moved[start][1]);
        }
        const int M = 4 * 1024 * 1024;
        byte[] o = new byte[(us.Length + tail.Count + M - 1) / M * M];
        head.CopyTo(o, 0);
        tail.CopyTo(o, us.Length);
        return o;
    }

    void OpenRom(byte[] bytes) {
        string p = Path.Combine(tmp, "rom.z64");
        File.WriteAllBytes(p, bytes);
        ROM rom = ROM.Instance;
        rom.clearSegments();
        rom.readFile(p);
        SetFixedSegments();
        pristine = (byte[])rom.Bytes.Clone();
        Globals.behaviorNameEntries.Clear();
        outw.WriteLine("rom:" + v + "\t" + Hash(bytes));
    }

    static void SetFixedSegments() {
        ROM rom = ROM.Instance;
        rom.setSegment(0x15, Globals.seg15_location[0], Globals.seg15_location[1], false, null);
        rom.setSegment(0x02, Globals.seg02_location[0], Globals.seg02_location[1], rom.isSegmentMIO0(0x02, null), rom.Seg02_isFakeMIO0, rom.Seg02_uncompressedOffset, null);
    }

    bool Load(ushort id) {
        Array.Copy(pristine, ROM.Instance.Bytes, pristine.Length);
        Type t = typeof(Fast3DScripts);
        t.GetField("tempMaterial", F).SetValue(null, new TempMaterial());
        FieldInfo vf = t.GetField("vertices", F);
        vf.SetValue(null, Array.CreateInstance(vf.FieldType.GetElementType(), 16));
        level = new Level(id, 1);
        LevelScripts.parse(ref level, 0x15, 0);
        if (level.Areas.Count == 0) return false;
        level.CurrentAreaID = level.Areas[0].AreaID;
        return true;
    }

    textureEditor Form() {
        var form = (textureEditor)FormatterServices.GetUninitializedObject(typeof(textureEditor));
        try { Call0(form, "InitializeComponent", 0); }
        catch (System.Resources.MissingManifestResourceException) { }
        form.GetType().GetField("level", F).SetValue(form, level);
        return form;
    }

    static void LoadLists(textureEditor f) {
        Call0(f, "loadModelsOnlyButtonSet", 0);
        Call0(f, "loadObjectsOnlyButtonSet", 0);
        Call0(f, "loadLevelOnlyButtonSet", 0);
    }

    string ClickLevel(textureEditor f, RadioButtonWithInfo b) {
        b.PerformClick();
        return string.Join("\t", Last(Get<Control>(f, "info_SegmentAddress").Text), Last(Get<Control>(f, "info_Address").Text),
            Last(Get<Control>(f, "info_Format").Text), Last(Get<Control>(f, "info_Width").Text) + "x" + Last(Get<Control>(f, "info_Height").Text),
            Hash(b.Pixels));
    }

    static List<RadioButtonWithInfo> Buttons(Control panel) { return panel.Controls.Cast<RadioButtonWithInfo>().ToList(); }

    void Png(int w, int h) {
        using (Bitmap b = new Bitmap(w, h, PixelFormat.Format32bppArgb)) {
            for (int y = 0; y < h; y++)
                for (int x = 0; x < w; x++)
                    b.SetPixel(x, y, (x + y) % 5 == 0 ? Color.FromArgb(0, 0, 0, 0)
                        : Color.FromArgb(255, (x * 7 + y * 3) & 255, (x * 5 + y * 11) & 255, (x * 13 + y) & 255));
            Script.File = Path.Combine(tmp, "import.png");
            b.Save(Script.File, ImageFormat.Png);
        }
    }

    string Outcome() {
        string r = Script.Messages.Count > 0 ? "refused\t" + Script.Messages[0] : Hash(ROM.Instance.Bytes);
        Script.Messages.Clear();
        return r;
    }

    void LevelTab(ushort id) {
        textureEditor f = Form();
        LoadLists(f);
        var imports = new List<RadioButtonWithInfo>();
        var formats = new HashSet<string>();
        for (int c = 0; c < 4; c++) {
            Get<Control>(f, catButtons[c]).PerformClick();
            var sb = new StringBuilder();
            int i = 0;
            foreach (RadioButtonWithInfo b in Buttons(Get<Control>(f, "iconsPanel"))) {
                string row;
                try { row = ClickLevel(f, b); }
                catch (NullReferenceException) { row = b.Address.ToString("X8") + "\tuntagged"; }
                sb.Append(row).Append('\n');
                if (id == 0x09) outw.WriteLine("tex:{0}:{1:X2}:{2}:{3:D3}\t{4}", v, id, cats[c], i, row);
                i++;
                string[] col = row.Split('\t');
                if (c == 0 && col.Length > 2 && formats.Add(col[2] + (col[1] == "N/A"))) imports.Add(b);
            }
            outw.WriteLine("list:{0}:{1:X2}:{2}\t{3}\t{4}", v, id, cats[c], i, Hash(Encoding.ASCII.GetBytes(sb.ToString())));
        }
        foreach (uint address in imports.Select(b => b.Address).ToList()) {
            Load(id);
            f = Form();
            LoadLists(f);
            Get<Control>(f, catButtons[0]).PerformClick();
            RadioButtonWithInfo b = Buttons(Get<Control>(f, "iconsPanel")).First(x => x.Address == address);
            b.PerformClick();
            Png(b.BitmapImage.Width, b.BitmapImage.Height);
            Get<Control>(f, "lt_importImage").PerformClick();
            outw.WriteLine("import:{0}:{1:X2}:{2:X8}\t{3}", v, id, address, Outcome());
        }
        Load(id);
    }

    void OtherTab(ushort id, bool import) {
        textureEditor f = Form();
        Call0(f, "loadOtherTexturesTab", 0);
        string[] names = Get<string[]>(f, "ot_list_names");
        var picks = new List<int[]>();
        for (int g = 0; g < names.Length; g++) {
            Buttons2(f)[g].PerformClick();
            var seen = new HashSet<string>();
            int i = 0;
            foreach (RadioButtonWithInfo b in Buttons(Get<Control>(f, "ot_pan_icons"))) {
                b.PerformClick();
                string seg = Last(Get<Control>(f, "ot_info_SegAddress").Text), rom = Last(Get<Control>(f, "ot_info_RomAddress").Text), fmt = Last(Get<Control>(f, "ot_info_Format").Text);
                outw.WriteLine("other:{0}:{1:X2}:{2}:{3:D3}\t{4}\t{5}\t{6}\t{7}\t{8}\t{9}x{10}\t{11}", v, id, g, i, names[g], Get<Control>(f, "ot_name").Text.Substring(6),
                    seg, rom, fmt, Last(Get<Control>(f, "ot_info_width").Text), Last(Get<Control>(f, "ot_info_height").Text), Hash(b.Pixels));
                if (seen.Add(seg.Substring(0, 2) + fmt)) picks.Add(new[] { g, i });
                i++;
            }
        }
        if (!import) return;
        foreach (int[] p in picks) {
            Load(id);
            f = Form();
            Call0(f, "loadOtherTexturesTab", 0);
            Buttons2(f)[p[0]].PerformClick();
            RadioButtonWithInfo b = Buttons(Get<Control>(f, "ot_pan_icons"))[p[1]];
            b.PerformClick();
            Png(b.BitmapImage.Width, b.BitmapImage.Height);
            string r;
            try { Get<Control>(f, "ot_importImage").PerformClick(); r = Outcome(); }
            catch (ArgumentException) { r = Outcome() + "\tsegment write failed"; }
            outw.WriteLine("otherimport:{0}:{1:X2}:{2}:{3:D3}\t{4}", v, id, p[0], p[1], r);
        }
        Load(id);
    }

    static List<RadioButton> Buttons2(textureEditor f) { return Get<Control>(f, "ot_pan_groupButtons").Controls.Cast<RadioButton>().ToList(); }

    void SetColor(textureEditor f) {
        Get<NumericUpDown>(f, "numericUpDown_Red").Value = 3;
        Get<NumericUpDown>(f, "numericUpDown_Green").Value = 17;
        Get<NumericUpDown>(f, "numericUpDown_Blue").Value = 30;
    }

    textureEditor SkyForm(ushort id, ushort area) {
        Load(id);
        level.CurrentAreaID = area;
        textureEditor f = Form();
        Call0(f, "loadBackgroundImage", 0);
        return f;
    }

    void SkyTab(ushort id) {
        foreach (ushort area in level.Areas.Select(a => a.AreaID).ToList()) {
            Load(id);
            level.CurrentAreaID = area;
            AreaBackgroundInfo bg = level.getCurrentArea().bgInfo;
            string head = string.Format("{0:X8}\t{1:X4}\t{2}\t{3:X8}\t{4}\t{5}", bg.address, bg.id_or_color, bg.isEndCakeImage ? 1 : 0, bg.romLocation, bg.usesFog ? 1 : 0,
                string.Join(",", bg.fogColor_romLocation.Select(l => l.ToString("X8"))));
            bool sky = bg.address != 0 && !bg.isEndCakeImage;
            string key = string.Format("{0}:{1:X2}:{2:X2}", v, id, area);
            textureEditor f = SkyForm(id, area);
            Bitmap img = sky ? (Bitmap)Get<Control>(f, "sb_imageBox").BackgroundImage : null;
            outw.WriteLine("sky:" + key + "\t" + head + "\t" + (img == null ? "-\t-\t-" : Last(Get<Control>(f, "sb_info_Width").Text) + "x" + Last(Get<Control>(f, "sb_info_Height").Text)
                + "\t" + Last(Get<Control>(f, "sb_info_RomAddress").Text) + "\t" + Hash(Rgba(img))));
            if (bg.isEndCakeImage || bg.romLocation == 0) continue;
            if (img != null) {
                Png(img.Width, img.Height);
                Get<Control>(f, "sb_importImage").PerformClick();
                outw.WriteLine("skyimport:" + key + "\t" + Outcome());
            }
            f = SkyForm(id, area);
            Get<RadioButton>(f, "sb_useSolidColor").Checked = true;
            SetColor(f);
            string color = Outcome();
            Call0(f, "textureEditor_FormClosed", 2);
            outw.WriteLine("skycolor:" + key + "\t" + color + "\t" + Outcome());
            if (img != null) {
                f = SkyForm(id, area);
                Get<RadioButton>(f, "sb_useSolidColor").Checked = true;
                SetColor(f);
                Get<RadioButton>(f, "sb_useTexture").Checked = true;
                outw.WriteLine("skytexture:" + key + "\t" + Outcome());
            }
        }
        Load(id);
    }

    public void Run(string path) {
        outw = Console.Out;
        Console.SetOut(TextWriter.Null);
        tmp = Path.Combine(Path.GetTempPath(), "quad64_textures_oracle_" + System.Diagnostics.Process.GetCurrentProcess().Id);
        Directory.CreateDirectory(tmp);
        try {
            byte[] us = File.ReadAllBytes(path);
            foreach (string name in new[] { "us", "ext" }) {
                v = name;
                OpenRom(name == "us" ? us : Extend(us));
                foreach (ushort id in ROM.Instance.levelIDs.Values.ToList()) {
                    if (!Load(id)) { outw.WriteLine("list:{0}:{1:X2}:none\t0\t-", v, id); continue; }
                    LevelTab(id);
                    SkyTab(id);
                    if (id == 0x09 || id == 0x10) OtherTab(id, id == 0x09);
                }
            }
        } finally {
            Directory.Delete(tmp, true);
        }
        outw.Flush();
    }
}
