// Oracle: 3D viewer output and camera math from the ORIGINAL Quad64 code (tickets 21, 22, 23).
// EVERY source file of orig/Quad64.csproj except Program.cs is compiled in unmodified, with the original OpenTK.
// Only the few lines of MainForm that drive them are repeated here: GL state of glControl1_Load, projection of
// glControl1_Resize, glControl1_Paint (drawEverything) and selectObject (collision in black + drawPicking).
// Drawing goes to an offscreen framebuffer of W x H pixels; it needs an X server (use xvfb-run).
// Rows (tab separated, first column = key):
//   cam:<step>              name posX posY posZ lookX lookY lookZ yaw pitch then the 16 matrix values, row by row
//   img:<lvl>:<area>:<view> hex RGB of the frame box-averaged to 80x60 cells, top row first
//   pick:<lvl>:<area>:<view> 80x60 cell centres, top row first, comma separated: 0 = nothing, else kind(1|2|3)*1000+index
//   tri:<lvl>:<area>        AreaModel.getNumberOfTrianglesInModel
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Text;
using OpenTK;
using OpenTK.Graphics;
using OpenTK.Graphics.OpenGL;
using Quad64;
using Quad64.Scripts;
using Quad64.src;
using Quad64.src.JSON;
using Quad64.src.LevelInfo;
using Quad64.src.Scripts;

class RenderOracle {
    static void Main(string[] args) {
        string packages = Path.GetFullPath(Path.Combine(args[1], "../../../orig/packages"));
        AppDomain.CurrentDomain.AssemblyResolve += (s, e) => {
            if (e.Name.StartsWith("OpenTK.GLControl")) return Assembly.LoadFrom(packages + "/OpenTK.GLControl.3.0.1/lib/net20/OpenTK.GLControl.dll");
            if (e.Name.StartsWith("OpenTK")) return Assembly.LoadFrom(packages + "/OpenTK.3.0.1/lib/net20/OpenTK.dll");
            if (e.Name.StartsWith("Newtonsoft.Json")) return Assembly.LoadFrom(packages + "/Newtonsoft.Json.13.0.1/lib/net45/Newtonsoft.Json.dll");
            return null;
        };
        Start(args);
    }

    [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
    static void Start(string[] args) {
        Runner.Run(Path.GetFullPath(args[0]), Path.GetFullPath(Path.Combine(args[1], "../../../orig/data")));
    }
}

class Runner {
    const int W = 640, H = 480, CELLS_X = 80, CELLS_Y = 60;
    static TextWriter o;
    static Matrix4 camMtx = Matrix4.Identity, ProjMatrix;

    static string F(float f) { return f.ToString("R", CultureInfo.InvariantCulture); }

    static void Cam(int n, string name, Camera c) {
        var v = new List<float> { c.Position.X, c.Position.Y, c.Position.Z, c.LookAt.X, c.LookAt.Y, c.LookAt.Z, c.Yaw, c.Pitch };
        for (int r = 0; r < 4; r++) for (int k = 0; k < 4; k++) v.Add(camMtx[r, k]);
        o.WriteLine("cam:{0:00}\t{1}\t{2}", n, name, string.Join("\t", v.ConvertAll(F)));
    }

    static void CameraScript(Level level) {
        Camera c = new Camera();
        c.setLevel(level);
        int n = 0;
        Action<string> row = name => Cam(n++, name, c);
        c.updateMatrix(ref camMtx); row("start");
        Action<int, int> look = (x, y) => { c.resetMouseStuff(); c.updateCameraMatrixWithMouse(100, 100, ref camMtx); c.updateCameraMatrixWithMouse(100 + x, 100 + y, ref camMtx); c.resetMouseStuff(); };
        Action<int, int> pan = (x, y) => { Vector3 p = c.Position; c.resetMouseStuff(); c.updateCameraOffsetWithMouse(p, 100, 100, W, H, ref camMtx); c.updateCameraOffsetWithMouse(p, 100 + x, 100 + y, W, H, ref camMtx); c.resetMouseStuff(); };
        look(40, -25); row("look 40 -25");
        c.updateCameraMatrixWithScrollWheel(180, ref camMtx); row("scroll 180");
        c.updateCameraMatrixWithScrollWheel(-50, ref camMtx); row("scroll -50");
        c.updateCameraOffsetDirectly(50, 0, ref camMtx); row("strafe 50 0");
        c.updateCameraOffsetDirectly(-50, 0, ref camMtx); row("strafe -50 0");
        pan(33, -21); row("pan 33 -21");
        look(-700, 900); row("look -700 900");
        look(300, -2000); row("look 300 -2000");
        Globals.camSpeedMultiplier = 2.5f;
        c.updateCameraMatrixWithScrollWheel(180, ref camMtx); row("speed 2.5 scroll 180");
        pan(10, 20); row("pan 10 20");
        Globals.camSpeedMultiplier = 1.0f;
        foreach (LookDirection d in new[] { LookDirection.TOP, LookDirection.BOTTOM, LookDirection.LEFT, LookDirection.RIGHT, LookDirection.FRONT, LookDirection.BACK }) {
            c.setCameraMode_LookDirection(d, ref camMtx); row("direction " + d);
            look(15, 40); row("look 15 40");
            c.updateCameraMatrixWithScrollWheel(180, ref camMtx); row("scroll 180");
        }
        c.setCameraMode_LookDirection(LookDirection.TOP, ref camMtx); row("direction TOP");
        Globals.list_selected = 0; Globals.item_selected = 1;
        Object3D obj = level.getCurrentArea().Objects[1];
        o.WriteLine("target\t{0}\t{1}\t{2}\t{3}", obj.xPos, obj.yPos, obj.zPos, obj.yRot);
        c.setCameraMode(CameraMode.ORBIT, ref camMtx); row("orbit");
        look(50, 30); row("look 50 30");
        c.updateCameraMatrixWithScrollWheel(180, ref camMtx); row("scroll 180");
        c.updateCameraMatrixWithScrollWheel(5000, ref camMtx); row("scroll 5000");
        pan(-20, -500); row("pan -20 -500");
        c.setCameraMode(CameraMode.FLY, ref camMtx); row("fly");
        look(5, 5); row("look 5 5");
        Globals.list_selected = -1; Globals.item_selected = -1;
    }

    static byte[] Read() {
        byte[] px = new byte[W * H * 4];
        GL.ReadPixels(0, 0, W, H, OpenTK.Graphics.OpenGL.PixelFormat.Rgba, PixelType.UnsignedByte, px);
        return px;
    }

    static void Matrices() {
        GL.MatrixMode(MatrixMode.Projection);
        GL.LoadMatrix(ref ProjMatrix);
        GL.MatrixMode(MatrixMode.Modelview);
        GL.LoadMatrix(ref camMtx);
    }

    static void Shot(Level level, string key, string png) {
        GL.ClearColor(Color.CornflowerBlue);
        GL.Clear(ClearBufferMask.ColorBufferBit | ClearBufferMask.DepthBufferBit);
        Matrices();
        level.getCurrentArea().drawEverything();
        byte[] px = Read();
        if (png != null) {
            Bitmap b = new Bitmap(W, H);
            for (int y = 0; y < H; y++) for (int x = 0; x < W; x++) { int i = ((H - 1 - y) * W + x) * 4; b.SetPixel(x, y, Color.FromArgb(px[i], px[i + 1], px[i + 2])); }
            b.Save(Path.Combine(png, key.Replace(':', '_') + ".png"));
        }
        int cw = W / CELLS_X, ch = H / CELLS_Y;
        StringBuilder s = new StringBuilder();
        for (int cy = 0; cy < CELLS_Y; cy++) for (int cx = 0; cx < CELLS_X; cx++) {
            int[] sum = new int[3];
            for (int y = 0; y < ch; y++) for (int x = 0; x < cw; x++) {
                int i = ((H - 1 - (cy * ch + y)) * W + cx * cw + x) * 4;
                for (int k = 0; k < 3; k++) sum[k] += px[i + k];
            }
            for (int k = 0; k < 3; k++) s.Append((sum[k] / (cw * ch)).ToString("x2"));
        }
        o.WriteLine("img:{0}\t{1}", key, s);

        GL.ClearColor(1.0f, 1.0f, 1.0f, 1.0f);
        GL.Clear(ClearBufferMask.ColorBufferBit | ClearBufferMask.DepthBufferBit);
        Matrices();
        level.getCurrentArea().collision.drawCollisionMap(true);
        level.getCurrentArea().drawPicking();
        px = Read();
        List<string> codes = new List<string>();
        for (int cy = 0; cy < CELLS_Y; cy++) for (int cx = 0; cx < CELLS_X; cx++) {
            int i = ((H - 1 - (cy * ch + ch / 2)) * W + cx * cw + cw / 2) * 4;
            byte r = px[i], g = px[i + 1], b = px[i + 2];
            bool none = (r == g && g == b && (b == 255 || b == 0)) || !(b > 0 && b < 4);
            codes.Add(none ? "0" : (b * 1000 + g * 256 + r).ToString());
        }
        o.WriteLine("pick:{0}\t{1}", key, string.Join(",", codes));
    }

    public static void Run(string rom, string data) {
        o = Console.Out;
        Console.SetOut(TextWriter.Null);
        string tmp = Path.Combine(Path.GetTempPath(), "quad64-render-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tmp + "/data");
        foreach (string f in Directory.GetFiles(data, "*.json")) File.Copy(f, tmp + "/data/" + Path.GetFileName(f));
        Environment.CurrentDirectory = tmp;
        try {
            for (int i = 0; i < 4; i++) Globals.multi_selected_nodes.Add(new List<int>());
            using (GameWindow window = new GameWindow(W, H, new GraphicsMode(32, 24, 0, 0), "oracle", GameWindowFlags.Default, DisplayDevice.Default, 1, 0, GraphicsContextFlags.Default)) {
                window.MakeCurrent();
                Console.Error.WriteLine("GL: " + GL.GetString(StringName.Renderer) + " " + GL.GetString(StringName.Version));
                int fbo = GL.GenFramebuffer();
                GL.BindFramebuffer(FramebufferTarget.Framebuffer, fbo);
                int color = GL.GenRenderbuffer();
                GL.BindRenderbuffer(RenderbufferTarget.Renderbuffer, color);
                GL.RenderbufferStorage(RenderbufferTarget.Renderbuffer, RenderbufferStorage.Rgba8, W, H);
                GL.FramebufferRenderbuffer(FramebufferTarget.Framebuffer, FramebufferAttachment.ColorAttachment0, RenderbufferTarget.Renderbuffer, color);
                int depth = GL.GenRenderbuffer();
                GL.BindRenderbuffer(RenderbufferTarget.Renderbuffer, depth);
                GL.RenderbufferStorage(RenderbufferTarget.Renderbuffer, RenderbufferStorage.DepthComponent24, W, H);
                GL.FramebufferRenderbuffer(FramebufferTarget.Framebuffer, FramebufferAttachment.DepthAttachment, RenderbufferTarget.Renderbuffer, depth);
                if (GL.CheckFramebufferStatus(FramebufferTarget.Framebuffer) != FramebufferErrorCode.FramebufferComplete) throw new Exception("framebuffer");

                GL.Enable(EnableCap.Blend);
                GL.BlendFunc(BlendingFactor.SrcAlpha, BlendingFactor.OneMinusSrcAlpha);
                GL.Enable(EnableCap.DepthTest);
                GL.DepthFunc(DepthFunction.Lequal);
                GL.Enable(EnableCap.Texture2D);
                GL.Enable(EnableCap.AlphaTest);
                GL.AlphaFunc(AlphaFunction.Gequal, 0.5f);
                GL.Disable(EnableCap.CullFace);
                GL.Viewport(0, 0, W, H);
                ProjMatrix = Matrix4.CreatePerspectiveFieldOfView(Globals.FOV * ((float)Math.PI / 180.0f), (float)W / (float)H, 100f, 100000f);

                ROM.Instance.readFile(rom);
                BehaviorNameFile.parseBehaviorNames(Globals.getDefaultBehaviorNamesPath());
                ModelComboFile.parseObjectCombos(Globals.getDefaultObjectComboPath());
                ROM r = ROM.Instance;
                r.setSegment(0x15, Globals.seg15_location[0], Globals.seg15_location[1], false, null);
                r.setSegment(0x02, Globals.seg02_location[0], Globals.seg02_location[1],
                    r.isSegmentMIO0(0x02, null), r.Seg02_isFakeMIO0, r.Seg02_uncompressedOffset, null);
                string png = Environment.GetEnvironmentVariable("ORACLE_PNG");
                bool first = true;
                foreach (ushort id in new ushort[] { 0x10, 0x09, 0x18, 0x06, 0x05, 0x17 }) {
                    Level level = new Level(id, 1);
                    LevelScripts.parse(ref level, 0x15, 0);
                    level.CurrentAreaID = level.Areas[0].AreaID;
                    if (first) CameraScript(level);
                    first = false;
                    o.WriteLine("tri:{0:X2}:{1:X2}\t{2}", id, level.CurrentAreaID, level.getCurrentArea().AreaModel.getNumberOfTrianglesInModel());
                    Camera c = new Camera();
                    c.setLevel(level);
                    c.updateMatrix(ref camMtx);
                    string key = string.Format("{0:X2}:{1:X2}:", id, level.CurrentAreaID);
                    Shot(level, key + "fly", png);
                    c.setCameraMode_LookDirection(LookDirection.TOP, ref camMtx);
                    Shot(level, key + "top", png);
                    Globals.list_selected = 0; Globals.item_selected = 1;
                    c.setCameraMode(CameraMode.ORBIT, ref camMtx);
                    Shot(level, key + "orbit", png);
                    Globals.list_selected = -1; Globals.item_selected = -1;
                }
                ErrorCode err = GL.GetError();
                if (err != ErrorCode.NoError) throw new Exception("GL error " + err);
            }
            o.Flush();
        } finally {
            Environment.CurrentDirectory = "/";
            Directory.Delete(tmp, true);
        }
    }
}
