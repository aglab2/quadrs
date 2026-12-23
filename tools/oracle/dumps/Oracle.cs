// Oracle: script dump window (ticket 25), driven through the ORIGINAL Quad64 code.
// Compiled in unmodified: ROM, Globals, Level/Object3D/Warp, LevelScripts, GeoScripts, Fast3DScripts,
// BehaviorScripts, the JSON loaders and the whole ScriptDumps form (ScriptDumps.cs + ScriptDumps_Tabs/**),
// against the original OpenTK.dll and Newtonsoft.Json.dll from orig/packages.
// Stubbed: System.Windows.Forms (just enough of the controls to hold state and raise the events wired in
// ScriptDumps.Designer.cs), Model3D/ContentPipe/CollisionMap (the originals need an OpenGL context; dump lists
// and hasGeoDisplayList are verbatim). SendMessage (scroll position only) resolves to mono's support library, which logs each call to stderr.
// The displayed text is the RTF the form assigns, with \cf1 \cf2 removed and \line turned into '\n'.
// Rows (tab separated, first column = key):
//   sort:label:<i>            label                     (from ScriptDumps.Designer.cs)
//   option:<name>             label default             (from ScriptDumps.Designer.cs)
//   names:<file>              count sha1                distinct combo names of a combo file, OrderBy(name)
//   crash:<lvl>               the original throws while opening the window (an area without display lists);
//                             its rows come from a form opened on level 0x09 and pointed at this level
//   ls:<lvl>                  lines sha1 shaAll
//   geo:<lvl>:<A|M><id>       lines sha1 shaAll
//   f3d:<lvl>:<A|M><id>       lists sha1 shaAll addresses   (texts of all display lists concatenated)
//   beh:<lvl>:<addr>          lines sha1 shaAll | err exception   (only when it differs from an earlier level)
//   sort:<lvl>:<step>         count sha1 selected       object list after sorting by step 0,1..6,0 in sequence,
//                             the item in the middle being selected first; list lines are name model addr behavior
//   ui:<lvl>:<geo|f3d|beh>    sha1                      "name\ntext\n" of every object in the initial order
//   line:<kind>:<op>:<n>      first three distinct lines of an opcode (default options)
//   syn:<kind>:<n>            blob entry text           synthetic script in segment 0x19 (text: newline -> \n)
// sha1 = text with default options; shaAll = texts of all 32 option combinations concatenated, bit 0 ROM
// address, 1 segment address, 2 comments, 3 indent, 4 format.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using Quad64;
using Quad64.src.Forms;
using Quad64.src.JSON;
using Quad64.src.LevelInfo;
using Quad64.src.Scripts;
using Quad64.Scripts;

namespace System.Windows.Forms {
    using System.Drawing;
    class Control {
        public Color BackColor, ForeColor;
        public string Name = "";
        public int Width = 100, Height = 20;
        public Point Location;
        public Size Size;
        public IntPtr Handle { get { return IntPtr.Zero; } }
        public List<Control> Controls = new List<Control>();
        public virtual string Text { get; set; }
    }
    class Form : Control { }
    class Panel : Control { }
    class Label : Control { }
    class TabPage : Control { }
    class SplitContainer : Control { }
    enum Appearance { Button }
    enum FlatStyle { Flat }
    class RichTextBox : Control {
        string text = "";
        public bool WordWrap;
        public override string Text { get { return text; } set { text = value; } }
        public void Clear() { text = ""; }
        public void ResetText() { text = ""; }
        public string Rtf {
            set {
                int start = value.IndexOf("\\fs17\\cf1 ");
                if (start < 0 || !value.EndsWith("}")) throw new Exception("unexpected RTF");
                string body = value.Substring(start + 10, value.Length - start - 11);
                body = body.Replace("\\line ", "\n").Replace("\\cf1 ", "").Replace("\\cf2 ", "");
                if (body.IndexOfAny(new[] { '\\', '{', '}' }) >= 0) throw new Exception("unexpected RTF control");
                text = body;
            }
        }
    }
    class CheckBox : Control {
        bool c;
        public event EventHandler CheckedChanged;
        public bool Checked { get { return c; } set { if (c != value) { c = value; if (CheckedChanged != null) CheckedChanged(this, null); } } }
    }
    class RadioButton : CheckBox {
        public Appearance Appearance;
        public ContentAlignment TextAlign;
        public FlatStyle FlatStyle;
    }
    class ListControl : Control {
        int index = -1;
        public event EventHandler SelectedIndexChanged;
        public int SelectedIndex { get { return index; } set { if (index != value) { index = value; if (SelectedIndexChanged != null) SelectedIndexChanged(this, null); } } }
        protected void Reset() { index = -1; }
    }
    class ListBox : ListControl {
        public class Collection : List<object> {
            public ListBox owner;
            public new void Clear() { base.Clear(); owner.Reset(); }
        }
        public Collection Items = new Collection();
        public ListBox() { Items.owner = this; }
        public object SelectedItem { get { return SelectedIndex < 0 ? null : Items[SelectedIndex]; } }
    }
    class ComboBox : ListControl { }
    class TabControl : ListControl {
        public TabPage SelectedTab = new TabPage();
        public TabControl() { SelectedIndex = 0; }
    }
    enum DrawItemState { Selected = 1 }
    class DrawItemEventArgs {
        public int Index; public DrawItemState State; public Graphics Graphics; public Font Font; public Rectangle Bounds; public Color ForeColor;
        public DrawItemEventArgs(Graphics g, Font f, Rectangle b, int i, DrawItemState s, Color fg, Color bg) { }
        public void DrawBackground() { }
        public void DrawFocusRectangle() { }
    }
}

namespace Quad64 {
    class ContentPipe {
        public static Texture2D LoadTexture(ref System.Drawing.Bitmap bitmap) { return new Texture2D(0, bitmap.Width, bitmap.Height); }
        public static Texture2D LoadTexture(string path) { return null; }
    }

    class Model3D {
        public class MeshData {
            public OpenTK.Vector3[] vertices;
            public uint[] indices;
            public Texture2D texture;
        }
        public OpenTK.Vector3 UpperBoundary, LowerBoundary;
        public uint GeoDataSegAddress { get; set; }
        public ModelBuilder builder = new ModelBuilder();
        public List<MeshData> meshes = new List<MeshData>();
        public List<ScriptDumpCommandInfo> GeoLayoutCommands_ForDump = new List<ScriptDumpCommandInfo>();
        public List<List<ScriptDumpCommandInfo>> Fast3DCommands_ForDump = new List<List<ScriptDumpCommandInfo>>();
        public List<uint> geoDisplayLists = new List<uint>();

        public bool hasGeoDisplayList(uint value)
        {
            for (int i = 0; i < geoDisplayLists.Count; i++)
            {
                if (geoDisplayLists[i] == value)
                    return true;
            }
            geoDisplayLists.Add(value);
            Fast3DCommands_ForDump.Add(new List<ScriptDumpCommandInfo>());
            return false;
        }
        public void buildBuffers() { }
        public void drawModel(OpenTK.Vector3 s, OpenTK.Quaternion r, OpenTK.Vector3 p) { }
    }
}

namespace Quad64.src.Scripts {
    class CollisionMap {
        public void AddVertex(OpenTK.Vector3 v) { }
        public void AddTriangle(uint a, uint b, uint c) { }
        public void NewTriangleList(int id) { }
        public uint getTriangleCount() { return 0; }
        public void buildCollisionMap() { }
        public void drawCollisionMap(bool picking) { }
    }
}

namespace Quad64.src.Forms {
    using System.Windows.Forms;
    partial class ScriptDumps {
        TabControl sd_tabs, subTabsLevel, subTabsObjects;
        TabPage tabLevel, tabObjects;
        RichTextBox lt_ls_textbox, lt_gls_textbox, lt_f3d_textbox, ot_gls_textbox, ot_f3d_textbox, ot_beh_textbox;
        CheckBox IndentCB, wordWrapCB, FormatCB, CommCB, SegAddrCB, showRomCB;
        Panel panel1, lt_gls_radioPanel, lt_f3d_radioPanel, listObjectsSortPanel;
        ListBox lt_f3d_listbox, listBoxObjects, ot_f3d_listbox;
        SplitContainer splitContainer1;
        Label ListObjectsSortLabel;
        ComboBox comboBoxObjectSort;

        void InitializeComponent() {
            sd_tabs = new TabControl(); subTabsLevel = new TabControl(); subTabsObjects = new TabControl();
            tabLevel = new TabPage(); tabObjects = new TabPage();
            lt_ls_textbox = new RichTextBox { Name = "lt_ls_textbox" };
            lt_gls_textbox = new RichTextBox { Name = "lt_gls_textbox" };
            lt_f3d_textbox = new RichTextBox { Name = "lt_f3d_textbox" };
            ot_gls_textbox = new RichTextBox { Name = "ot_gls_textbox" };
            ot_f3d_textbox = new RichTextBox { Name = "ot_f3d_textbox" };
            ot_beh_textbox = new RichTextBox { Name = "ot_beh_textbox" };
            IndentCB = new CheckBox { Checked = true }; FormatCB = new CheckBox { Checked = true };
            CommCB = new CheckBox { Checked = true }; SegAddrCB = new CheckBox { Checked = true };
            showRomCB = new CheckBox { Checked = true }; wordWrapCB = new CheckBox();
            panel1 = new Panel(); lt_gls_radioPanel = new Panel(); lt_f3d_radioPanel = new Panel(); listObjectsSortPanel = new Panel();
            lt_f3d_listbox = new ListBox(); listBoxObjects = new ListBox(); ot_f3d_listbox = new ListBox();
            splitContainer1 = new SplitContainer(); ListObjectsSortLabel = new Label(); comboBoxObjectSort = new ComboBox();
            sd_tabs.SelectedIndexChanged += sd_tabs_SelectedIndexChanged;
            subTabsLevel.SelectedIndexChanged += subTabsLevel_SelectedIndexChanged;
            lt_f3d_listbox.SelectedIndexChanged += lt_f3d_listbox_SelectedIndexChanged;
            comboBoxObjectSort.SelectedIndexChanged += comboBoxObjectSort_SelectedIndexChanged;
            listBoxObjects.SelectedIndexChanged += listBoxObjects_SelectedIndexChanged;
            subTabsObjects.SelectedIndexChanged += subTabsObjects_SelectedIndexChanged;
            ot_f3d_listbox.SelectedIndexChanged += ot_f3d_listbox_SelectedIndexChanged;
            foreach (CheckBox b in new[] { IndentCB, FormatCB, CommCB, SegAddrCB, showRomCB }) b.CheckedChanged += updateScriptDump;
            wordWrapCB.CheckedChanged += updateScriptDumpWordWrap;
        }

        public void reopen(Level l) {
            level = l;
            sd_tabs.SelectedIndex = 0;
            comboBoxObjectSort = new ComboBox();
            comboBoxObjectSort.SelectedIndexChanged += comboBoxObjectSort_SelectedIndexChanged;
            initObjectList();
        }

        public string Shown { get { return currentTextbox.Text; } }
        public List<ObjectComboEntry> Combos { get { return objectCombos; } }

        void options(int mask) {
            CheckBox[] boxes = { showRomCB, SegAddrCB, CommCB, IndentCB, FormatCB };
            for (int i = 0; i < 5; i++) boxes[i].Checked = (mask >> i & 1) != 0;
        }

        public string[] renderAll(Action organize) {
            RichTextBox saved = currentTextbox;
            string[] o = new string[32];
            for (int m = 0; m < 32; m++) {
                currentTextbox = new RichTextBox();
                options(m);
                organize();
                o[m] = currentTextbox.Text;
            }
            currentTextbox = saved;
            return o;
        }

        public string[] levelTexts() {
            return renderAll(() => organizeCurrentLevelScript(level.LevelScriptCommands_ForDump));
        }
        public string[] geoTexts(Model3D m) { return renderAll(() => organizeCurrentGeoLayoutScript(m.GeoLayoutCommands_ForDump)); }
        public string[] f3dTexts(List<ScriptDumpCommandInfo> l) { return renderAll(() => organizeCurrentFast3DScript(l)); }
        public string[] behTexts(uint address) {
            List<ScriptDumpCommandInfo> dump = new List<ScriptDumpCommandInfo>();
            BehaviorScripts.parse(ref dump, address);
            return renderAll(() => organizeCurrentBehaviorScript(dump));
        }

        public string[] f3dList() { return ot_f3d_listbox.Items.Select(i => i.ToString()).ToArray(); }
        public void objectsTab(int sub) { sd_tabs.SelectedIndex = 1; subTabsObjects.SelectedIndex = sub; }
        public void selectObject(int i) { listBoxObjects.SelectedIndex = i; }
        public int selected() { return listBoxObjects.SelectedIndex; }
        public void sortBy(int i) { comboBoxObjectSort.SelectedIndex = i; }
    }
}

class DumpsOracle {
    static TextWriter golden;
    static readonly System.Security.Cryptography.SHA1 sha = System.Security.Cryptography.SHA1.Create();
    static readonly Dictionary<string, List<string>> lines = new Dictionary<string, List<string>>();

    static string hash(string s) { return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(s))).Replace("-", "").ToLower(); }
    static void row(string key, params object[] cols) { golden.WriteLine(key + "\t" + string.Join("\t", cols)); }

    static void sample(string kind, string text) {
        foreach (string l in text.Split('\n')) {
            if (l.Length == 0) continue;
            string op = l.Substring(l.IndexOf(']') + 1).TrimStart().Substring(0, 2);
            string k = "line:" + kind + ":" + op;
            if (!lines.ContainsKey(k)) lines[k] = new List<string>();
            if (lines[k].Count < 3 && !lines[k].Contains(l)) lines[k].Add(l);
        }
    }

    static object[] summary(string kind, string[] t) {
        sample(kind, t[31]);
        return new object[] { t[31].Count(c => c == '\n'), hash(t[31]), hash(string.Concat(t)) };
    }

    static void models(ScriptDumps d, string key, Model3D m) {
        if (m.GeoLayoutCommands_ForDump.Count > 0) row("geo:" + key, summary("geo", d.geoTexts(m)));
        if (m.Fast3DCommands_ForDump.Count == 0) return;
        StringBuilder all = new StringBuilder(), def = new StringBuilder();
        List<string> addresses = new List<string>();
        foreach (var list in m.Fast3DCommands_ForDump) {
            string[] t = d.f3dTexts(list);
            sample("f3d", t[31]);
            def.Append(t[31]);
            all.Append(string.Concat(t));
            addresses.Add(list.Count > 0 ? list[0].segAddress.ToString("X8") : "<Error 80>");
        }
        row("f3d:" + key, m.Fast3DCommands_ForDump.Count, hash(def.ToString()), hash(all.ToString()), string.Join(",", addresses));
    }

    static Level load(ushort id) {
        Level level = new Level(id, 1);
        LevelScripts.parse(ref level, 0x15, 0);
        if (level.Areas.Count == 0) return level;
        level.sortAndAddNoModelEntries();
        level.CurrentAreaID = level.Areas[0].AreaID;
        return level;
    }

    static string objectList(ScriptDumps d) {
        StringBuilder sb = new StringBuilder();
        foreach (ObjectComboEntry o in d.Combos)
            sb.Append(o.Name + "\t" + o.ModelID.ToString("X2") + "\t" + o.ModelSegmentAddress.ToString("X8") + "\t" + o.Behavior.ToString("X8") + "\n");
        return sb.ToString();
    }

    static ScriptDumps open(Level l) {
        try { return new ScriptDumps(l); }
        catch (ArgumentOutOfRangeException) {
            ScriptDumps d = new ScriptDumps(donor);
            d.reopen(l);
            return d;
        }
    }

    static bool opens(Level l) {
        try { new ScriptDumps(l); return true; } catch (ArgumentOutOfRangeException) { return false; }
    }

    static readonly Dictionary<uint, string> seenBeh = new Dictionary<uint, string>();

    static void level(ushort id) {
        string lvl = id.ToString("X2");
        Level l = load(id);
        if (l.Areas.Count == 0) throw new Exception("level " + lvl + " has no areas");
        if (!opens(l)) row("crash:" + lvl, "ArgumentOutOfRangeException");
        ScriptDumps d = open(l);
        row("ls:" + lvl, summary("ls", d.levelTexts()));
        foreach (Area a in l.Areas) models(d, lvl + ":A" + a.AreaID.ToString("X2"), a.AreaModel);
        foreach (var kv in l.ModelIDs.OrderBy(k => k.Key)) models(d, lvl + ":M" + kv.Key.ToString("X2"), kv.Value);
        foreach (uint b in d.Combos.Select(o => o.Behavior).Distinct().OrderBy(b => b)) {
            string cols;
            try { cols = string.Join("\t", summary("beh", d.behTexts(b))); }
            catch (Exception e) { cols = "err\t" + e.GetType().Name; }
            if (seenBeh.ContainsKey(b) && seenBeh[b] == cols) continue;
            seenBeh[b] = cols;
            row("beh:" + lvl + ":" + b.ToString("X8"), cols);
        }

        d = open(l);
        string[] kinds = { "geo", "f3d", "beh" };
        for (int k = 0; k < 3; k++) {
            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < d.Combos.Count; i++) {
                string text;
                try { d.objectsTab(k); d.selectObject(i); text = d.Shown; }
                catch (IndexOutOfRangeException) { text = "<exception>"; }
                sb.Append(d.Combos[i].Name).Append('\n').Append(text).Append('\n');
            }
            row("ui:" + lvl + ":" + kinds[k], hash(sb.ToString()));
        }

        d = open(l);
        d.objectsTab(0);
        d.selectObject(d.Combos.Count / 2);
        int[] steps = { 0, 1, 2, 3, 4, 5, 6, 0 };
        for (int i = 0; i < steps.Length; i++) {
            d.sortBy(steps[i]);
            row("sort:" + lvl + ":" + i, d.Combos.Count, hash(objectList(d)), d.selected());
        }
    }

    static void designer(string dir) {
        string src = File.ReadAllText(Path.Combine(dir, "../../../orig/src/Forms/ScriptDumps.Designer.cs"));
        Match items = Regex.Match(src, "comboBoxObjectSort.Items.AddRange\\(new object\\[\\] \\{(.*?)\\}", RegexOptions.Singleline);
        int n = 0;
        foreach (Match m in Regex.Matches(items.Groups[1].Value, "\"(.*?)\"")) row("sort:label:" + n++, m.Groups[1].Value);
        foreach (string b in new[] { "showRomCB", "SegAddrCB", "CommCB", "FormatCB", "IndentCB", "wordWrapCB" })
            row("option:" + b, Regex.Match(src, b + "\\.Text = \"(.*?)\"").Groups[1].Value, src.Contains(b + ".Checked = true") ? 1 : 0);
    }

    static void names(string data) {
        foreach (string r in new[] { "NA", "EU", "JP", "JS", "IQ" }) {
            Globals.objectComboEntries.Clear();
            ModelComboFile.parseObjectCombos(data + "/ObjectCombos_" + r + ".json");
            List<string> s = Globals.objectComboEntries.Select(o => o.Name).Distinct().OrderBy(x => x).ToList();
            row("names:" + r, s.Count, hash(string.Join("\n", s)));
            if (Environment.GetEnvironmentVariable("DUMP_NAMES") != null) foreach (string x in s) Console.Error.WriteLine(r + "\t" + x);
        }
    }

    static byte[] hex(string s) {
        s = s.Replace(" ", "");
        return Enumerable.Range(0, s.Length / 2).Select(i => Convert.ToByte(s.Substring(i * 2, 2), 16)).ToArray();
    }

    static void synthetic(string kind, int n, string blobHex, uint entry) {
        ROM rom = ROM.Instance;
        byte[] blob = hex(blobHex);
        Level l = new Level(0x09, 1);
        FieldInfo f = typeof(ROM).GetField("bytes", BindingFlags.NonPublic | BindingFlags.Instance);
        object saved = f.GetValue(rom);
        f.SetValue(rom, blob);
        rom.setSegment(0x19, 0, (uint)blob.Length, false, null);
        f.SetValue(rom, saved);
        ScriptDumps d = new ScriptDumps(donor);
        string[] t;
        Model3D m = new Model3D();
        if (kind == "ls") {
            LevelScripts.parse(ref l, 0x19, entry);
            d = open(l);
            t = d.levelTexts();
        } else if (kind == "geo") {
            GeoScripts.resetNodes();
            GeoScripts.parse(ref m, ref l, 0x19, entry, null);
            t = d.geoTexts(m);
        } else if (kind == "f3d") {
            m.Fast3DCommands_ForDump.Add(new List<ScriptDumpCommandInfo>());
            Fast3DScripts.parse(ref m, ref l, 0x19, entry, null, 0);
            t = d.f3dTexts(m.Fast3DCommands_ForDump[0]);
        } else {
            t = d.behTexts(0x19000000 | entry);
        }
        row("syn:" + kind + ":" + n, BitConverter.ToString(blob).Replace("-", ""), (0x19000000 | entry).ToString("X8"), t[31].Replace("\n", "\\n"), hash(string.Concat(t)));
    }

    static Level donor;

    static void synthetics() {
        StringBuilder ls = new StringBuilder("0B000000 01000000 ");
        for (int op = 0; op < 9; op++) ls.Append("0B08" + op.ToString("X2") + "00 0000000" + op + " 0C0C" + op.ToString("X2") + "00 00001234 19000000 0D0C" + op.ToString("X2") + "00 000000F0 19ABCDEF 0E08" + op.ToString("X2") + "00 89ABCDEF ");
        ls.Append("03040010 04040020 08041234 09040000 0A040000 0F040000 10040000 11081234 80271234 1208FFFF 80271234 1304ABCD 14040000 15040000 ");
        ls.Append("16100000 80100000 00123456 00ABCDEF ");
        for (int i = 0; i < 5; i++) ls.Append("1904000" + i + " ");
        ls.Append("1B040000 1C040000 1D040000 1E040000 ");
        ls.Append("1F080500 19000000 ");
        ls.Append("2418157B 0064FF38 012C0010 00200030 01020304 13001234 250C0001 00000001 13002EC0 ");
        ls.Append("26080A09 050B0000 26080A09 030B0000 26080A10 050B0000 27080A09 050B0000 27080A09 030B8000 27080A10 050B0000 ");
        ls.Append("280C1B05 0064FF38 012C0000 280C1B03 8000FF38 7FFF0000 280CF005 0064FF38 012C0000 ");
        ls.Append("2B0C0500 FFA6FE0C 7FFF8000 2F080000 19000000 3004000A ");
        for (int i = 0; i < 8; i++) ls.Append("3104000" + i + " ");
        ls.Append("32040000 3308010A 11223300 3308000A 11223300 34040000 34040100 36080000 00420000 37040021 38040021 ");
        ls.Append("3B0C0100 0064FF38 012C8001 230C0001 00000002 00000003 35041234 3A040001 3F060102 0304 20040000 ");
        ls.Append("1F080200 19000000 26080A09 050B0000 280C0A02 00010002 00030000 20040000 ");
        ls.Append("05080000 1900" + "ADDR" + " 02040000");
        string s = ls.ToString().Replace(" ", "");
        int at = s.IndexOf("0508000019");
        s = s.Replace("ADDR", (at / 2 + 8).ToString("X4"));
        synthetic("ls", 0, s, 8);

        StringBuilder g = new StringBuilder("03000000 B8000000 00000000 00000000 ");
        g.Append("0B000000 08000005 00A08000 FFF07FFF 0A01002D 0064FF38 8029AA3C 0C000000 0C010000 04000000 0D000000 FE0C1F40 0E000003 8029DB48 ");
        g.Append("0F000001 00000001 00020003 00040005 80287D30 10010000 0064FF38 012C0010 00200030 01020304 ");
        g.Append("11000064 FF38012C 12000064 FF38012C 13010064 FF38012C 19000008 13048000 00000000 00000000 14000064 FF38012C 15050000 19000008 21000000 ");
        g.Append("16000001 00B40064 160000FF 01FFFFFF 17000000 1801FFFF 8029D924 19001234 00000000 1900FFFF 00000000 19000009 802763D4 1A000000 00000000 ");
        foreach (string v in new[] { "00010000", "00004000", "00000001", "0001FFFF", "00005555", "FFFFFFFF", "00001999", "00028F5C", "0000199A" }) g.Append("1D000000 " + v + " ");
        g.Append("1C000000 00000000 00000000 1E000000 00000000 1F000000 00000000 00000000 00000000 20001234 2000FFFF 00000000 19000000 02000000 19000000 05000000 06000000 07000000 09000000 02010000 19000000 01000000");
        synthetic("geo", 0, g.ToString(), 16);

        StringBuilder f = new StringBuilder("B8000000 00000000 01020304 05060708 090A0B0C 0D0E0F10 00010002 00030000 00040005 06070809 ");
        
        f.Append("00000000 12345678 01020040 19000008 03860010 19000008 03880010 19000010 03820010 19000010 040F0010 19000018 04000020 19000008 06000000 19000000 ");
        f.Append("B6000000 00001000 B7000000 00000200 B9000002 00000000 BA000C02 00002000 BB000001 FFFFFFFF BC000002 80000040 BD000000 00000000 BE000000 0000000C BF000000 000A141E ");
        foreach (string op in new[] { "E4", "E5", "E6", "E7", "E8", "E9", "EA", "EB", "EC", "ED", "EE", "EF", "F6", "F7", "F8", "F9", "FA", "FB", "FE", "FF" }) f.Append(op + "123456 789ABCDE ");
        for (int i = 0; i < 32; i++) f.Append("FD" + (i * 8 + 1).ToString("X2") + "0000 19000008 ");
        f.Append("F0000000 07000000 F0000000 0703C000 F2000000 0007C07C F2000000 000FC0FC F3000000 077FF100 F3000000 07000000 F5100000 07000000 F5100000 00014050 FC123456 789ABCDE FCFFFFFF FFFE793C ");
        f.Append("06010000 19000000");
        synthetic("f3d", 0, f.ToString(), 0x28);

        StringBuilder b = new StringBuilder("03000000 ");
        b.Append("00040000 02000000 19000000 0500000A 07000000 08000000 0C000000 802A1234 0D058000 0E06FFFF 0F078000 1008FFFF 11090040 120A0F0F ");
        b.Append("130B1234 00080000 160C0010 00200000 170D0010 00040000 18000000 19000000 1A000000 1B000054 1C000000 00000012 13001234 1D000000 1E000000 1F010203 20040506 ");
        b.Append("21000000 22000000 23000000 006400C8 24000000 25100000 260A0000 27260000 05008000 28070000 2900ABCD 00012345 13001234 2A000000 07001234 2B000000 00640050 00280000 ");
        b.Append("2C000000 00000012 13001234 2D000000 2E000000 006400C8 2F000000 00000010 30000000 001EFE70 FFCE03E8 03E800C8 00000000 3200000A 320000FF 34200002 35000000 36210000 1234ABCD 37000000 1234ABCD 38000000 01000000 09000000");
        synthetic("beh", 0, b.ToString(), 4);
        synthetic("beh", 1, "02000000 19000010 0A000000 0B000000 06000000", 0);
        synthetic("beh", 2, "05000003 04000000 1900000C 0B000000", 0);
    }

    static void run(string romPath, string dir) {
        string data = Path.Combine(dir, "../../../orig/data");
        designer(dir);
        names(data);
        ROM rom = ROM.Instance;
        BindingFlags priv = BindingFlags.NonPublic | BindingFlags.Instance;
        byte[] bytes = File.ReadAllBytes(romPath);
        typeof(ROM).GetField("bytes", priv).SetValue(rom, bytes);
        typeof(ROM).GetField("writeMask", priv).SetValue(rom, new byte[bytes.Length]);
        typeof(ROM).GetMethod("checkROM", priv).Invoke(rom, null);
        Globals.objectComboEntries.Clear();
        Globals.behaviorNameEntries.Clear();
        BehaviorNameFile.parseBehaviorNames(data + "/BehaviorNames.json");
        ModelComboFile.parseObjectCombos(data + "/" + Path.GetFileName(Globals.getDefaultObjectComboPath()));
        rom.setSegment(0x15, Globals.seg15_location[0], Globals.seg15_location[1], false, null);
        rom.setSegment(0x02, Globals.seg02_location[0], Globals.seg02_location[1],
            rom.isSegmentMIO0(0x02, null), rom.Seg02_isFakeMIO0, rom.Seg02_uncompressedOffset, null);
        donor = load(0x09);
        foreach (ushort id in rom.levelIDs.Values) level(id);
        foreach (var kv in lines)
            for (int i = 0; i < kv.Value.Count; i++) row(kv.Key + ":" + i, kv.Value[i]);
        synthetics();
    }

    static void Main(string[] args) {
        string dir = args[1];
        AppDomain.CurrentDomain.AssemblyResolve += (s, e) => {
            string name = new AssemblyName(e.Name).Name;
            string p = Path.Combine(dir, "../../../orig/packages", name == "OpenTK" ? "OpenTK.3.0.1/lib/net20" : "Newtonsoft.Json.13.0.1/lib/net45", name + ".dll");
            return File.Exists(p) ? Assembly.LoadFrom(p) : null;
        };
        golden = Console.Out;
        Console.SetOut(TextWriter.Null);
        run(args[0], dir);
        golden.Flush();
    }
}
