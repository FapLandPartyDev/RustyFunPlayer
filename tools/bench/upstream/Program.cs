// Twin of crates/rfp-core/benches/upstream.rs. The generators, sizes and
// benchmark names must stay identical; tools/bench/compare.py matches them.
using BenchmarkDotNet.Attributes;
using BenchmarkDotNet.Configs;
using BenchmarkDotNet.Exporters.Json;
using BenchmarkDotNet.Jobs;
using BenchmarkDotNet.Running;
using BenchmarkDotNet.Toolchains.InProcess.Emit;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using System.Globalization;
using System.Text;

ReferenceDependencies.Verify();
CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
UpstreamBenchmarks.Initialize();

var artifacts = args.Length > 0 ? args[0] : "BenchmarkDotNet.Artifacts";
var config = ManualConfig.CreateMinimumViable()
    .AddJob(Job.Default.WithToolchain(InProcessEmitToolchain.Instance))
    .AddExporter(JsonExporter.Full)
    .WithArtifactsPath(artifacts);
BenchmarkRunner.Run<UpstreamBenchmarks>(config, args.Skip(1).ToArray());

public class UpstreamBenchmarks
{
    private const int Actions = 20_000;
    private const int Ticks = 10_000;
    private const double TickSeconds = .005;
    private const int Seeks = 10_000;
    private const int Frames = 1_000;
    private const int Precision = 4;
    private const double IntervalMs = 20;

    private string _text;
    private KeyframeCollection _keyframes;
    private double[] _seeks;
    private DeviceAxis[] _axes;
    private Dictionary<DeviceAxis, double> _values;

    // DeviceAxis keeps process-wide state, so it is set up once before the runner starts.
    public static void Initialize() => DeviceAxis.InitializeFromDevice(new DeviceSettings
    {
        OutputPrecision = Precision,
        Axes = new(new[] { "L0", "L1", "L2", "R0", "R1", "R2" }
            .Select(name => new DeviceAxisSettings { Name = name, Enabled = true, DefaultValue = .5 }))
    });

    [GlobalSetup]
    public void Setup()
    {
        var text = new StringBuilder("""{"version":"1.0","inverted":false,"range":100,"actions":[""");
        for (var index = 0; index < Actions; index++)
        {
            if (index > 0)
                text.Append(',');
            var at = index * 50 + index * 37 % 23;
            var pos = index * 61 % 101;
            text.Append(CultureInfo.InvariantCulture, $$"""{"at":{{at}},"pos":{{pos}}}""");
        }
        text.Append("]}");
        _text = text.ToString();

        var result = FunscriptReader.Default.FromText("bench.funscript", "bench", _text);
        _keyframes = result.Resource.Keyframes;
        if (_keyframes.Count != Actions)
            throw new InvalidDataException($"Expected {Actions} keyframes, read {_keyframes.Count}");

        var duration = _keyframes[^1].Position;
        var state = 0x2545_f491_4f6c_dd1dUL;
        _seeks = new double[Seeks];
        for (var index = 0; index < Seeks; index++)
        {
            state = unchecked(state * 6_364_136_223_846_793_005UL + 1_442_695_040_888_963_407UL);
            _seeks[index] = (state >> 11) / (double)(1UL << 53) * duration;
        }

        _axes = new[] { "L0", "L1", "L2", "R0", "R1", "R2" }.Select(DeviceAxis.Parse).ToArray();
        _values = _axes.ToDictionary(axis => axis, _ => double.NaN);
    }

    [Benchmark(Description = "funscript/parse")]
    public object FunscriptParse() => FunscriptReader.Default.FromText("bench.funscript", "bench", _text);

    [Benchmark(Description = "keyframes/playback_linear")]
    public double PlaybackLinear() => Playback(InterpolationType.Linear);

    [Benchmark(Description = "keyframes/playback_pchip")]
    public double PlaybackPchip() => Playback(InterpolationType.Pchip);

    [Benchmark(Description = "keyframes/playback_makima")]
    public double PlaybackMakima() => Playback(InterpolationType.Makima);

    [Benchmark(Description = "keyframes/seek")]
    public int Seek()
    {
        var sum = 0;
        foreach (var position in _seeks)
            sum += _keyframes.SearchForIndexBefore(position);
        return sum;
    }

    // SerialOutputTarget reuses one dictionary and formats it once per update.
    [Benchmark(Description = "tcode/frame_sr6")]
    public int FrameSr6()
    {
        var bytes = 0;
        for (var frame = 0; frame < Frames; frame++)
        {
            for (var axis = 0; axis < _axes.Length; axis++)
                _values[_axes[axis]] = FrameValue(frame, axis);
            bytes += DeviceAxis.ToString(_values, IntervalMs).Length;
        }
        return bytes;
    }

    private static double FrameValue(int frame, int axis) => (frame * 7_919 + axis * 104_729) % 10_000 / 9_999.0;

    private double Playback(InterpolationType mode)
    {
        var index = _keyframes.SearchForIndexBefore(0);
        var sum = 0d;
        for (var tick = 0; tick < Ticks; tick++)
        {
            var position = tick * TickSeconds;
            index = _keyframes.AdvanceIndex(index, position);
            if (index >= 0 && index + 1 < _keyframes.Count)
                sum += _keyframes.Interpolate(index, position, mode);
        }
        return sum;
    }
}
