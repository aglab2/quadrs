// Test doubles for what the original texture editor needs but cannot run headless: a minimal
// System.Windows.Forms (controls keep values and raise the same events the original code listens to, file
// dialogs return Script.File, message boxes are recorded), and the GL-backed viewer classes.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Drawing;

static class Script {
    public static string File = null;
    public static List<string> Messages = new List<string>();
}

namespace System.Windows.Forms {
    enum Appearance { Normal, Button }
    enum FlatStyle { Flat, Popup, Standard, System }
    enum ImageLayout { None, Tile, Center, Stretch, Zoom }
    enum BorderStyle { None, FixedSingle, Fixed3D }
    enum HorizontalAlignment { Left, Right, Center }
    enum DialogResult { None, OK, Cancel }
    enum MessageBoxButtons { OK }
    enum MessageBoxIcon { Exclamation }
    enum MessageBoxDefaultButton { Button1 }
    enum AutoScaleMode { None, Font }
    enum FormBorderStyle { None, FixedSingle }
    enum FormStartPosition { CenterParent, CenterScreen, WindowsDefaultLocation }
    enum SizeGripStyle { Auto, Show, Hide }
    [Flags] enum AnchorStyles { None = 0, Top = 1, Bottom = 2, Left = 4, Right = 8 }

    struct Padding {
        public Padding(int all) { }
        public Padding(int l, int t, int r, int b) { }
    }
    class FlatButtonAppearance {
        public int BorderSize { get; set; }
        public Color BorderColor { get; set; }
        public Color MouseOverBackColor { get; set; }
        public Color CheckedBackColor { get; set; }
        public Color MouseDownBackColor { get; set; }
    }
    class FormClosedEventArgs : EventArgs { }
    class TabControlEventArgs : EventArgs { }
    delegate void FormClosedEventHandler(object sender, FormClosedEventArgs e);
    delegate void TabControlEventHandler(object sender, TabControlEventArgs e);

    class ControlCollection : IEnumerable {
        readonly Control owner;
        readonly List<Control> items = new List<Control>();
        public ControlCollection(Control owner) { this.owner = owner; }
        public int Count { get { return items.Count; } }
        public void Add(Control c) { c.Parent = owner; items.Add(c); }
        public void AddRange(Control[] cs) { foreach (Control c in cs) Add(c); }
        public void Remove(Control c) { items.Remove(c); }
        public void Clear() { foreach (Control c in items) c.Parent = null; items.Clear(); }
        public IEnumerator GetEnumerator() { return items.GetEnumerator(); }
    }

    class Control {
        ControlCollection controls;
        public ControlCollection Controls { get { if (controls == null) controls = new ControlCollection(this); return controls; } }
        public Control Parent;
        public event EventHandler Click;
        public string Text { get; set; }
        public string Name { get; set; }
        public object Tag { get; set; }
        public int Width { get; set; }
        public int Height { get; set; }
        public int TabIndex { get; set; }
        public bool TabStop { get; set; }
        public bool AutoSize { get; set; }
        public bool AutoScroll { get; set; }
        bool disabled;
        public bool Enabled { get { return !disabled; } set { disabled = !value; } }
        public bool Visible { get; set; }
        public bool ReadOnly { get; set; }
        public bool UseVisualStyleBackColor { get; set; }
        public Color BackColor { get; set; }
        public Color ForeColor { get; set; }
        public Font Font { get; set; }
        public Point Location { get; set; }
        public Size Size { get; set; }
        public Padding Margin { get; set; }
        public Padding Padding { get; set; }
        public AnchorStyles Anchor { get; set; }
        public BorderStyle BorderStyle { get; set; }
        public FlatStyle FlatStyle { get; set; }
        public Image BackgroundImage { get; set; }
        public ImageLayout BackgroundImageLayout { get; set; }
        protected bool DoubleBuffered { get; set; }
        FlatButtonAppearance flat;
        public FlatButtonAppearance FlatAppearance { get { if (flat == null) flat = new FlatButtonAppearance(); return flat; } }
        public void SuspendLayout() { }
        public void ResumeLayout(bool b) { }
        public void PerformLayout() { }
        public void Update() { }
        public void Refresh() { }
        protected virtual void OnBeforeClick() { }
        public void PerformClick() { OnBeforeClick(); if (Click != null) Click(this, EventArgs.Empty); }
        protected virtual void Dispose(bool disposing) { }
    }
    class Label : Control { public ContentAlignment TextAlign { get; set; } }
    class TextBox : Control { public HorizontalAlignment TextAlign { get; set; } }
    class Panel : Control { }
    class Button : Control { public ContentAlignment TextAlign { get; set; } }
    class PictureBox : Control, System.ComponentModel.ISupportInitialize {
        public void BeginInit() { }
        public void EndInit() { }
    }
    class CheckBox : Control { public bool Checked { get; set; } }
    class RadioButton : Control {
        bool on;
        public Appearance Appearance { get; set; }
        public ContentAlignment TextAlign { get; set; }
        public event EventHandler CheckedChanged;
        public bool Checked {
            get { return on; }
            set {
                if (on == value) return;
                on = value;
                if (on && Parent != null)
                    foreach (Control c in Parent.Controls) {
                        RadioButton rb = c as RadioButton;
                        if (rb != null && rb != this) rb.Checked = false;
                    }
                if (CheckedChanged != null) CheckedChanged(this, EventArgs.Empty);
            }
        }
        protected override void OnBeforeClick() { Checked = true; }
    }
    class NumericUpDown : Control, System.ComponentModel.ISupportInitialize {
        decimal v;
        public decimal Maximum { get; set; }
        public event EventHandler ValueChanged;
        public decimal Value {
            get { return v; }
            set { if (v == value) return; v = value; if (ValueChanged != null) ValueChanged(this, EventArgs.Empty); }
        }
        public void BeginInit() { }
        public void EndInit() { }
    }
    class TabPage : Panel { }
    class TabControl : Control {
        public ControlCollection TabPages { get { return Controls; } }
        public int SelectedIndex { get; set; }
        public event TabControlEventHandler Selected;
    }
    class Form : Control {
        public SizeF AutoScaleDimensions { get; set; }
        public AutoScaleMode AutoScaleMode { get; set; }
        public Size ClientSize { get; set; }
        public FormBorderStyle FormBorderStyle { get; set; }
        public Icon Icon { get; set; }
        public bool MaximizeBox { get; set; }
        public bool MinimizeBox { get; set; }
        public bool ShowIcon { get; set; }
        public bool ShowInTaskbar { get; set; }
        public SizeGripStyle SizeGripStyle { get; set; }
        public FormStartPosition StartPosition { get; set; }
        public event FormClosedEventHandler FormClosed;
        public event EventHandler Load;
    }
    class FileDialog {
        public string FileName { get; set; }
        public string Filter { get; set; }
        public int FilterIndex = 1;
        public DialogResult ShowDialog() {
            if (Script.File == null) return DialogResult.Cancel;
            FileName = Script.File;
            return DialogResult.OK;
        }
    }
    class OpenFileDialog : FileDialog { }
    class SaveFileDialog : FileDialog { }
    static class MessageBox {
        public static DialogResult Show(string text) { Script.Messages.Add(text); return DialogResult.OK; }
        public static DialogResult Show(string text, string caption, MessageBoxButtons b, MessageBoxIcon i, MessageBoxDefaultButton d) { return Show(text); }
    }
}

namespace Quad64.src.JSON {
    class SettingsFile {
        public static void SaveGlobalSettings(string profileName) { }
    }
}

namespace Quad64.src.Viewer {
    static class BoundingBox {
        public static void draw_solid(OpenTK.Vector3 s, OpenTK.Quaternion r, OpenTK.Vector3 p, Color c, OpenTK.Vector3 u, OpenTK.Vector3 l) { }
        public static void draw(OpenTK.Vector3 s, OpenTK.Quaternion r, OpenTK.Vector3 p, Color c, OpenTK.Vector3 u, OpenTK.Vector3 l) { }
    }
}

namespace Quad64.src.Scripts {
    class CollisionMap {
        public void AddVertex(OpenTK.Vector3 v) { }
        public void AddTriangle(uint a, uint b, uint c) { }
        public void NewTriangleList(int id) { }
        public void buildCollisionMap() { }
        public uint getTriangleCount() { return 0; }
        public void drawCollisionMap(bool b) { }
        public short dropToGround(OpenTK.Vector3 pos) { return 0; }
    }
}

namespace Quad64 {
    class ContentPipe {
        public static Texture2D LoadTexture(ref Bitmap bitmap) { return new Texture2D(0, bitmap.Width, bitmap.Height); }
        public static Texture2D LoadTexture(string s) { return new Texture2D(0, 1, 1); }
    }
    class Model3D {
        public class MeshData { public Texture2D texture; }
        public OpenTK.Vector3 UpperBoundary, LowerBoundary;
        public uint GeoDataSegAddress { get; set; }
        public Quad64.src.Scripts.ModelBuilder builder = new Quad64.src.Scripts.ModelBuilder();
        public List<MeshData> meshes = new List<MeshData>();
        public List<List<ScriptDumpCommandInfo>> Fast3DCommands_ForDump = new List<List<ScriptDumpCommandInfo>>();
        public List<ScriptDumpCommandInfo> GeoLayoutCommands_ForDump = new List<ScriptDumpCommandInfo>();
        public List<uint> geoDisplayLists = new List<uint>();
        public bool hasGeoDisplayList(uint value) {
            for (int i = 0; i < geoDisplayLists.Count; i++) if (geoDisplayLists[i] == value) return true;
            geoDisplayLists.Add(value);
            Fast3DCommands_ForDump.Add(new List<ScriptDumpCommandInfo>());
            return false;
        }
        public void buildBuffers() { }
        public void drawModel(OpenTK.Vector3 s, OpenTK.Quaternion r, OpenTK.Vector3 p) { }
    }
}

namespace Quad64.src.Forms.TextureEditorComponents {
    // Same properties as the original, plus the pixels when the bitmap was first assigned: AddNewImage draws a
    // thumbnail right after, and libgdiplus premultiplies the source bitmap in place while drawing it.
    class RadioButtonWithInfo : System.Windows.Forms.RadioButton {
        static readonly System.Runtime.CompilerServices.ConditionalWeakTable<Bitmap, byte[]> first = new System.Runtime.CompilerServices.ConditionalWeakTable<Bitmap, byte[]>();
        Bitmap image;
        public byte[] Pixels;
        public Texture2D texture { get; set; }
        public Bitmap BitmapImage { get { return image; } set { image = value; Pixels = first.GetValue(value, TexturesOracle.Rgba); } }
        public uint Address { get; set; }
    }
}
