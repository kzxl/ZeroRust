using System.Diagnostics;
using System.Reflection;
using System.Text.Json;

namespace WinFormsBench;

internal sealed record InventoryRow(
    string Sku,
    string Name,
    string Warehouse,
    string Stock,
    string Price,
    string Status);

internal static class Program
{
    private static readonly Stopwatch ProcessClock = Stopwatch.StartNew();

    [STAThread]
    private static void Main(string[] args)
    {
        var mode = "startup";
        var frames = 120;
        string? outPath = null;

        for (var i = 0; i < args.Length; i++)
        {
            if (args[i] == "--mode" && i + 1 < args.Length)
            {
                mode = args[++i];
            }
            else if (args[i] == "--frames" && i + 1 < args.Length && int.TryParse(args[i + 1], out var f))
            {
                frames = Math.Max(10, f);
                i++;
            }
            else if (args[i] == "--out" && i + 1 < args.Length)
            {
                outPath = args[++i];
            }
        }

        ApplicationConfiguration.Initialize();
        using var form = new BenchForm(mode, frames, outPath, ProcessClock);
        Application.Run(form);
    }
}

internal sealed class BenchForm : Form
{
    private readonly string _mode;
    private readonly int _frames;
    private readonly string? _outPath;
    private readonly Stopwatch _clock;
    private bool _started;

    private readonly List<(Label Title, Label Badge, ProgressBar Bar, CheckBox Check)> _controls = new(125);
    private readonly List<InventoryRow> _rows = new(10_000);
    private readonly List<int> _filtered = new(10_000);
    private DataGridView? _grid;

    public BenchForm(string mode, int frames, string? outPath, Stopwatch clock)
    {
        _mode = mode;
        _frames = frames;
        _outPath = outPath;
        _clock = clock;

        Text = $"WinForms Bench - {mode}";
        ClientSize = new Size(1280, 800);
        BackColor = Color.FromArgb(248, 250, 252);
        DoubleBuffered = true;
        StartPosition = FormStartPosition.CenterScreen;

        BuildContent();
        Shown += OnFormShown;
    }

    private void BuildContent()
    {
        SuspendLayout();
        if (_mode == "startup")
        {
            var header = new Panel
            {
                Location = new Point(16, 16),
                Size = new Size(1248, 40),
                BackColor = Color.White,
                BorderStyle = BorderStyle.FixedSingle,
            };
            var lbl = new Label
            {
                Text = "WinForms Startup Benchmark",
                Location = new Point(12, 10),
                AutoSize = true,
                Font = new Font("Segoe UI", 10f, FontStyle.Bold),
            };
            header.Controls.Add(lbl);
            var bar = new ProgressBar
            {
                Location = new Point(16, 68),
                Size = new Size(1248, 14),
                Value = 100,
            };
            Controls.Add(header);
            Controls.Add(bar);
        }
        else if (_mode == "controls")
        {
            const int cols = 5;
            const int rows = 25;
            var cardW = 248;
            var cardH = 28;
            for (var r = 0; r < rows; r++)
            {
                for (var c = 0; c < cols; c++)
                {
                    var idx = r * cols + c;
                    var panel = new Panel
                    {
                        Location = new Point(8 + c * (cardW + 4), 8 + r * (cardH + 3)),
                        Size = new Size(cardW, cardH),
                        BackColor = Color.White,
                        BorderStyle = BorderStyle.FixedSingle,
                    };
                    var title = new Label
                    {
                        Text = $"Axis #{idx + 1:000}",
                        Location = new Point(4, 6),
                        Size = new Size(64, 16),
                        Font = new Font("Consolas", 8f),
                    };
                    var bar = new ProgressBar
                    {
                        Location = new Point(70, 8),
                        Size = new Size(92, 10),
                        Minimum = 0,
                        Maximum = 100,
                        Value = (idx * 7) % 100,
                    };
                    var badge = new Label
                    {
                        Text = $"{(idx * 7) % 100}%",
                        Location = new Point(166, 6),
                        Size = new Size(38, 16),
                        TextAlign = ContentAlignment.MiddleCenter,
                        BackColor = Color.FromArgb(224, 242, 254),
                        ForeColor = Color.FromArgb(2, 132, 199),
                        Font = new Font("Consolas", 8f, FontStyle.Bold),
                    };
                    var chk = new CheckBox
                    {
                        Location = new Point(214, 5),
                        Size = new Size(20, 18),
                        Checked = idx % 2 == 0,
                    };
                    panel.Controls.Add(title);
                    panel.Controls.Add(bar);
                    panel.Controls.Add(badge);
                    panel.Controls.Add(chk);
                    Controls.Add(panel);
                    _controls.Add((title, badge, bar, chk));
                }
            }
        }
        else if (_mode == "grid10k")
        {
            var warehouses = new[] { "HCM-A1", "HN-B2", "DN-C3", "BD-D4" };
            var families = new[] { "ZeroServo", "EtherCAT I/O", "Vision Cam", "Edge PLC", "PowerPSU" };
            for (var i = 0; i < 10_000; i++)
            {
                _rows.Add(new InventoryRow(
                    $"SKU-{i + 1:00000}",
                    $"{families[i % families.Length]} Series-{(i % 90) + 10}",
                    warehouses[(i / 3) % warehouses.Length],
                    ((i * 13 + 7) % 420).ToString(),
                    $"${28 + (i % 190)}.{(i * 17) % 100:00}",
                    i % 9 != 0 ? "READY" : "LOW"));
                _filtered.Add(i);
            }

            _grid = new DataGridView
            {
                Location = new Point(10, 10),
                Size = new Size(1260, 780),
                VirtualMode = true,
                ReadOnly = true,
                AllowUserToAddRows = false,
                AllowUserToDeleteRows = false,
                AllowUserToResizeRows = false,
                RowHeadersVisible = false,
                SelectionMode = DataGridViewSelectionMode.FullRowSelect,
                AutoSizeColumnsMode = DataGridViewAutoSizeColumnsMode.Fill,
                BackgroundColor = Color.White,
                BorderStyle = BorderStyle.FixedSingle,
                RowCount = _filtered.Count,
            };
            _grid.RowTemplate.Height = 26;
            typeof(DataGridView).InvokeMember(
                "DoubleBuffered",
                BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.SetProperty,
                null,
                _grid,
                new object[] { true });

            _grid.Columns.Add("SKU", "SKU");
            _grid.Columns.Add("Product", "Product");
            _grid.Columns.Add("Warehouse", "Warehouse");
            _grid.Columns.Add("Stock", "Stock");
            _grid.Columns.Add("Price", "Price");
            _grid.Columns.Add("Status", "Status");

            _grid.CellValueNeeded += (_, e) =>
            {
                if (e.RowIndex < 0 || e.RowIndex >= _filtered.Count) return;
                var r = _rows[_filtered[e.RowIndex]];
                e.Value = e.ColumnIndex switch
                {
                    0 => r.Sku,
                    1 => r.Name,
                    2 => r.Warehouse,
                    3 => r.Stock,
                    4 => r.Price,
                    _ => r.Status,
                };
            };
            Controls.Add(_grid);
        }
        ResumeLayout(true);
    }

    private void OnFormShown(object? sender, EventArgs e)
    {
        if (_started) return;
        _started = true;

        Refresh();
        Application.DoEvents();

        if (_mode == "startup")
        {
            var startupMs = _clock.Elapsed.TotalMilliseconds;
            EmitReport(startupMs, Array.Empty<double>(), "win32_gdi+");
            Close();
            return;
        }

        const int warmup = 15;
        var total = warmup + _frames;
        var samples = new List<double>(_frames);
        var frameWatch = new Stopwatch();
        var filterIdx = 0;

        for (var f = 1; f <= total; f++)
        {
            frameWatch.Restart();
            if (_mode == "controls")
            {
                SuspendLayout();
                for (var idx = 0; idx < _controls.Count; idx++)
                {
                    var pct = (idx * 7 + f * 3) % 100;
                    var item = _controls[idx];
                    item.Bar.Value = pct;
                    item.Badge.Text = $"{pct}%";
                    item.Check.Checked = ((idx + f) % 2) == 0;
                }
                ResumeLayout(false);
                Refresh();
            }
            else if (_mode == "grid10k" && _grid != null)
            {
                if (f % 20 == 0)
                {
                    filterIdx = (filterIdx + 1) % 4;
                    var q = filterIdx switch
                    {
                        0 => string.Empty,
                        1 => "ZeroServo",
                        2 => "HCM-A1",
                        _ => "Edge PLC",
                    };
                    ApplyFilter(q);
                    _grid.RowCount = _filtered.Count;
                }
                var maxStart = Math.Max(1, _filtered.Count - 22);
                _grid.FirstDisplayedScrollingRowIndex = (f * 37) % maxStart;
                _grid.Refresh();
            }
            Application.DoEvents();
            frameWatch.Stop();

            if (f > warmup)
            {
                samples.Add(frameWatch.Elapsed.TotalMilliseconds);
            }
        }

        var detail = _mode == "controls" ? "controls=500" : $"rows={_filtered.Count}";
        EmitReport(_clock.Elapsed.TotalMilliseconds, samples, detail);
        Close();
    }

    private void ApplyFilter(string q)
    {
        _filtered.Clear();
        if (string.IsNullOrEmpty(q))
        {
            for (var i = 0; i < _rows.Count; i++) _filtered.Add(i);
            return;
        }
        for (var i = 0; i < _rows.Count; i++)
        {
            if (_rows[i].Name.Contains(q, StringComparison.Ordinal) ||
                _rows[i].Warehouse.Contains(q, StringComparison.Ordinal))
            {
                _filtered.Add(i);
            }
        }
    }

    private void EmitReport(double startupMs, IReadOnlyList<double> samples, string detail)
    {
        using var proc = Process.GetCurrentProcess();
        proc.Refresh();
        const double mb = 1024.0 * 1024.0;
        var wsMb = proc.WorkingSet64 / mb;
        var privMb = proc.PrivateMemorySize64 / mb;

        double avg = startupMs, p50 = startupMs, p95 = startupMs, fps = 0.0;
        if (samples.Count > 0)
        {
            var sorted = samples.OrderBy(x => x).ToArray();
            avg = sorted.Average();
            p50 = sorted[sorted.Length / 2];
            var p95Idx = Math.Min(sorted.Length - 1, (int)(sorted.Length * 0.95));
            p95 = sorted[p95Idx];
            fps = avg > 0.0001 ? 1000.0 / avg : 0.0;
        }

        var payload = new
        {
            engine = "WinForms-NET8",
            mode = _mode,
            frames = samples.Count,
            startup_ms = Math.Round(startupMs, 3),
            avg_ms = Math.Round(avg, 3),
            p50_ms = Math.Round(p50, 3),
            p95_ms = Math.Round(p95, 3),
            fps = Math.Round(fps, 1),
            working_set_mb = Math.Round(wsMb, 2),
            private_mb = Math.Round(privMb, 2),
            present_mode = "GDI+-DoubleBuffered",
            detail,
        };

        var json = JsonSerializer.Serialize(payload);
        if (!string.IsNullOrWhiteSpace(_outPath))
        {
            var dir = Path.GetDirectoryName(_outPath);
            if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
            File.WriteAllText(_outPath, json);
        }
    }
}
