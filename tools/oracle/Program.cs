using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using System.Globalization;
using System.Text.Json;

ReferenceDependencies.Verify();
CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;
if (args[0] == "--json-buffer")
{
    JsonBufferProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--json-state")
{
    JsonStateProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--ordering")
{
    OrderingProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--text-reader")
{
    TextReaderProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--script-directory")
{
    ScriptDirectoryProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--file-pattern")
{
    FilePatternProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--name-matching")
{
    NameMatchingProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--ordinal")
{
    OrdinalProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--media-controls")
{
    MediaControlsProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--cadence")
{
    CadenceProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--media-resource")
{
    MediaResourceProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-resource")
{
    UriResourceProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-components")
{
    UriComponentsProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-minimal")
{
    UriMinimalProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-authority")
{
    UriAuthorityProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-iri")
{
    UriIriProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-normalization")
{
    UriNormalizationProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-unescape")
{
    UriUnescapeProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-host-text")
{
    UriHostTextProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-compression")
{
    UriCompressionProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-dns")
{
    UriDnsProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-ipv6")
{
    UriIpv6Probe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-ipv6-format")
{
    UriIpv6FormatProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--mpv-wire")
{
    await MpvWireProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-ipv4")
{
    UriIpv4Probe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--uri-scheme")
{
    UriSchemeProbe.Run(args[1], args[2]);
    return;
}
if (args[0] == "--native-paths")
{
    NativePathProbe.Run(args[1], args[2]);
    return;
}
var output = args[0];
var probing = args[0] == "--readers";
var nanObservations = args[0] == "--nan-observations";
var precision = !probing && !nanObservations && args.Length > 1 ? int.Parse(args[1], CultureInfo.InvariantCulture) : 4;
if (args.Contains("--media-builder-only"))
{
    File.WriteAllText(output, JsonSerializer.Serialize(new {
        Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        Runtime = Environment.Version.ToString(), Cases = MediaBuilderFixtures.Generate()
    }));
    return;
}
if (args.Contains("--media-paths-only"))
{
    File.WriteAllText(output, JsonSerializer.Serialize(new {
        Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        Runtime = Environment.Version.ToString(), Paths = MediaPathFixtures.Generate()
    }));
    return;
}
if (args.Contains("--media-identity-only"))
{
    File.WriteAllText(output, JsonSerializer.Serialize(new {
        Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        Runtime = Environment.Version.ToString(), Cases = MediaIdentityFixtures.Generate()
    }));
    return;
}
if (args.Contains("--devices-only"))
{
    File.WriteAllText(output, JsonSerializer.Serialize(new {
        Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        Runtime = Environment.Version.ToString(), Devices = DeviceFixtures.Generate()
    }));
    return;
}
DeviceAxis.InitializeFromDevice(new DeviceSettings
{
    OutputPrecision = precision,
    Axes = new((nanObservations ? new[] { "L0", "R0", "V0" } : probing ? new[] { "L0", "R0" } : new[] { "L0", "L1", "L2", "R0", "R1", "R2", "V0", "A0", "A1", "A2" })
        .Select(name => new DeviceAxisSettings { Name = name, Enabled = true, DefaultValue = name.StartsWith('V') ? 0 : .5 }))
});

if (args.Contains("--mpv-only"))
{
    File.WriteAllText(output, JsonSerializer.Serialize(new {
        Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        Runtime = Environment.Version.ToString(), Cases = MpvFixtures.Generate(), TimeSpans = MpvFixtures.TimeSpans(), SeekTimes = MpvFixtures.SeekTimes()
    }));
    return;
}

if (args.Contains("--interpolation-only"))
{
    File.WriteAllText(output, JsonSerializer.Serialize(new {
        Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        Runtime = Environment.Version.ToString(), Values = InterpolationFixtures.Generate()
    }));
    return;
}

if (args.Contains("--live-input-only"))
{
    File.WriteAllText(output, JsonSerializer.Serialize(new {
        Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        Runtime = Environment.Version.ToString(), Cases = TCodeInputFixtures.LiveCulture()
    }));
    return;
}

if (args.Contains("--tcode-symbols-only"))
{
    File.WriteAllText(output, JsonSerializer.Serialize(new {
        Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        Runtime = Environment.Version.ToString(), Precision = precision, Cases = TCodeSymbolsFixtures.Generate()
    }));
    return;
}

if (args.Contains("--output-only"))
{
    File.WriteAllText(output, JsonSerializer.Serialize(new {
        Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        Runtime = Environment.Version.ToString(), Precision = precision, Cases = OutputFixtures.Generate(), Stats = OutputStatsFixtures.Generate()
    }));
    return;
}

if (nanObservations)
{
    NanObservations.Verify(args[1]);
    return;
}

if (probing)
{
    using var writer = new StreamWriter(args[2], false, new System.Text.UTF8Encoding(false));
    foreach (var line in File.ReadLines(args[1]))
    {
        using var probeInput = JsonDocument.Parse(line);
        var item = probeInput.RootElement;
        var text = item.GetProperty("text").GetString();
        var result = item.GetProperty("kind").GetString() == "csv"
            ? CsvReader.Default.FromText("fixture", "oracle", text)
            : FunscriptReader.Default.FromText("fixture", "oracle", text);
        writer.WriteLine(JsonSerializer.Serialize(new
        {
            result.Name, result.Source,
            Success = result.IsSuccess, MultiAxis = result.IsMultiAxis,
            Resource = Resource(result.Resource),
            Resources = result.Resources?.Select(pair => new { Axis = pair.Key.Name, Resource = Resource(pair.Value) }).ToArray()
        }));
    }
    return;
}

List<Keyframe[]> inputs =
[
    [], [new(0, .5)], [new(0, 0), new(1, 1)],
    [new(0, .2), new(.5, .8), new(1, .1), new(2, .9), new(3, .5)],
    [new(2, .8), new(0, .1), new(1, .3), new(1, .9), new(2, .2)],
    [new(0, 0), new(.0005, 1), new(.001, 1), new(1, 1), new(2, .9995)],
    [new(-1, -.5), new(0, .25), new(1, 1.5)]
];
var rng = new Random(23006);
for (var sample = 0; sample < 32; sample++)
{
    var points = new List<Keyframe>(); var position = 0d;
    for (var index = 0; index < rng.Next(2, 35); index++)
    {
        position += .001 + rng.NextDouble() * 2;
        points.Add(new(position, rng.NextDouble()));
        if (index % 5 == 0) points.Add(new(position, rng.NextDouble()));
    }
    inputs.Add(points.OrderBy(_ => rng.Next()).ToArray());
}
var collections = inputs.Select(input =>
{
    var keyframes = new KeyframeCollection(); foreach (var keyframe in input) keyframes.Add(keyframe);
    var positions = keyframes.SelectMany(keyframe => new[] { keyframe.Position - .000001, keyframe.Position, keyframe.Position + .000001 })
        .Concat(new[] { -10d, 0d, 100d }).ToArray();
    var probes = positions.Select(position => new { Position = Bits(position), Before = keyframes.SearchForIndexBefore(position), After = keyframes.SearchForIndexAfter(position) }).ToArray();
    var segments = Enumerable.Range(0, Math.Max(0, keyframes.Count - 1)).Select(index => new
    {
        Index = index, IsGap = keyframes.IsGap(index), SkipGap = keyframes.SkipGap(index), GapDuration = Bits(keyframes.GapDuration(index)), Duration = Bits(keyframes.SegmentDuration(index)),
        Samples = new[] { 0d, .01, .1, .25, .5, .75, .9, .99, 1d }.SelectMany(fraction => Enum.GetValues<InterpolationType>().Select(mode =>
        {
            var position = keyframes[index].Position + (keyframes[index + 1].Position - keyframes[index].Position) * fraction;
            return new { Mode = mode.ToString().ToLowerInvariant(), Position = Bits(position), Value = Bits(keyframes.Interpolate(index, position, mode)) };
        })).ToArray()
    }).ToArray();
    return new { Input = input.Select(Frame), Frames = keyframes.Select(Frame), Probes = probes, Segments = segments };
}).ToArray();

var adversarial = File.ReadLines("tools/oracle/adversarial-cases.jsonl")
    .Select(line => JsonDocument.Parse(line).RootElement.Clone()).ToArray();
string[] scripts =
[
    "{}", "null", "[]", "{\"actions\":[]}",
    "{\"actions\":[{\"at\":0,\"pos\":0},{\"at\":1000,\"pos\":100}]}",
    "{\"actions\":[{\"at\":1000,\"pos\":10},{\"at\":0,\"pos\":50},{\"at\":1000,\"pos\":90},{\"at\":-1,\"pos\":-100},{\"at\":500,\"pos\":200}]}",
    "{\"ACTIONS\":[{\"AT\":\"500\",\"POS\":\"12.5\"},{\"pos\":30},{}]}",
    "{actions:[{at:0,pos:10}, {at:500,pos:90},], /* comment */}",
    "{'actions':[{'at':0,'pos':10},{'at':1000,'pos':90}]}",
    "{\"actions\":[{\"at\":null,\"pos\":20}]}",
    "{\"actions\":[{\"at\":0,\"pos\":null}]}",
    "{\"actions\":[{\"at\":0,\"pos\":50}]} trailing input",
    "{\"actions\":[{\"at\":-1,\"pos\":50}]}",
    "{\"actions\":[{\"at\":NaN,\"pos\":Infinity},{\"at\":1000,\"pos\":NaN}]}",
    "{\"actions\":[{\"at\":0,\"pos\":0}],\"axes\":[{\"id\":\"R0\",\"actions\":[{\"at\":100,\"pos\":25}]}]}",
    "{\"axes\":[{\"id\":\"L0\",\"actions\":[]},{\"id\":\"R0\",\"actions\":null}]}",
    "{\"axes\":[{\"id\":\"l0\",\"actions\":[{\"at\":0,\"pos\":50}]}]}",
    "{\"axes\":[{\"actions\":[{\"at\":0,\"pos\":50}]}]}",
    "{\"actions\":[null]}",
    "{\"actions\":[{\"at\":\"1,000\",\"pos\":\"30\"}]}",
    "{\"actions\":[{\"at\":0,\"pos\":50}],\"metadata\":{\"chapters\":[{\"name\":\"chapter\",\"startTime\":\"00:00:01\",\"endTime\":\"00:00:02\"}],\"bookmarks\":[{\"name\":\"bookmark\",\"time\":\"00:00:01.5\"}]}}"
];
scripts = scripts.Concat(new[] { "0", "1", "12", "24", "1:2", "25:00", "1:02:03", "25:00:00", "1.02:03:04", "1:02:03:04", "1:02:03:04.5", "1.02:03:04.1234567", "00:00:01.12345678", "00:00:.5", "00:00:00.5", "-00:00:01", " 00:00:01 ", "00:00:60", "10675199.02:48:05.4775807", "10675199.02:48:05.4775808", "-10675199.02:48:05.4775808" }
    .Select(time => "{\"actions\":[{}],\"metadata\":{\"bookmarks\":[{\"time\":\"" + time + "\"}]}}"))
    .Concat(new[] {
        "{\"actions\":[{}, {\"at\":1}],\"metadata\":{\"chapters\":[{\"name\":\"A\",\"startTime\":\"00:00:01\",\"endTime\":\"00:00:03\"},{\"name\":\"B\",\"startTime\":\"00:00:02\",\"endTime\":\"00:00:05\"},{\"name\":\"C\",\"startTime\":\"00:00:00\",\"endTime\":\"00:00:06\"}]}}",
        "{\"axes\":[{\"id\":\"unknown\",\"actions\":[null]}]}",
        "{\"actions\":[{}],\"axes\":[{\"id\":\"L0\",\"actions\":[{\"at\":1,\"pos\":2}]},{\"id\":\"L0\",\"actions\":[{\"at\":2,\"pos\":3}]}]}",
        "{\"actions\":[{\"at\":\"+Infinity\",\"pos\":\"nan\"}]}",
        "{\"actions\":[{\"at\":true,\"pos\":50}]}",
        "{\"actions\":[{\"at\":0,\"pos\":50,\"pos\":75}]}",
        "{\"actions\":[{\"at\":\"inf\",\"pos\":50}]}"
    }).ToArray();
scripts = scripts.Concat(adversarial.Where(item => item.GetProperty("kind").GetString() == "json")
    .Select(item => item.GetProperty("text").GetString())).ToArray();
var parsed = scripts.Select(text => new { Text = text, Result = Result(FunscriptReader.Default.FromText("fixture.funscript", "oracle", text)) }).ToArray();
var positionsForWire = new[] { double.NaN, double.NegativeInfinity, double.PositiveInfinity, -0d, -1e-12, double.Epsilon, 1e-100, 1e100, double.MaxValue, 0d, .00005, .0005, .001, .1, .25, .5, .50005, .75, .9999, 1d, -.1, 1.1 };
positionsForWire = positionsForWire.Concat(Enumerable.Range(0, 20).SelectMany(index =>
{
    var midpoint = (index + .5) / (int)(Math.Pow(10, precision) - 1);
    return new[] { Math.BitDecrement(midpoint), midpoint, Math.BitIncrement(midpoint) };
})).ToArray();
var intervals = new[] { double.NaN, double.NegativeInfinity, double.PositiveInfinity, -1e20, 1e20, -1.0, -.75, -.25, 0d, .24, .25, .49, .5, .74, .75, .99, 1d, 10d, 33.25, 1000.1 };
var wire = positionsForWire.SelectMany(value => intervals.Select(interval => new { Value = Bits(value), Interval = Bits(interval), Text = DeviceAxis.ToString(DeviceAxis.Parse("L0"), value, interval), DirtyFromHalf = DeviceAxis.IsValueDirty(value, .5), DirtyFromNaN = DeviceAxis.IsValueDirty(value, double.NaN), DirtyWithEpsilon = DeviceAxis.IsValueDirty(value, .5, .001) })).ToArray();
var csv = new[] { "", "0;0\n1;1\n", "time;value\n0,5;0,25\n1;2\n-1;0\n1;0.9\n", "1;0;0\ninvalid;1\n", "NaN;Infinity\n0;NaN\nInfinity;1\n", "(1);.5\n2-;.2\n3+;.3\n4;.4\n", " 1 ; 0.5 \r\n2;1\r3;0", "1e309;1\n", "inf;1\n", "1;0.5\n1;0.8\n0;0.2\n" }
    .Concat(adversarial.Where(item => item.GetProperty("kind").GetString() == "csv").Select(item => item.GetProperty("text").GetString()))
    .Select(text => new { Text = text, Result = Result(CsvReader.Default.FromText("fixture.csv", "oracle", text)) }).ToArray();
// StreamReader's BOM detection and replacement fallback are observable file behavior.
List<byte[]> byteInputs = [[], [0], [0xef], [0xef, 0xbb], [0xff], [0xfe]];
byte[][] prefixes = [[], [0xef, 0xbb, 0xbf], [0xff, 0xfe], [0xfe, 0xff], [0xff, 0xfe, 0, 0], [0, 0, 0xfe, 0xff]];
byte[][] tails = [[], [0], [0xff], [0, 0], [0, 0, 0], [0, 0, 0, 0],
    [0x00, 0xd8], [0x00, 0xdc], [0x00, 0xd8, 0x00, 0xdc], [0x00, 0xd8, 0xff],
    [0x00, 0x00, 0x11, 0x00], [0x00, 0x00, 0xd8, 0x00], [0x00, 0xd8, 0x00, 0x00],
    [0xef, 0xbb, 0xbf], [0xc0, 0xaf], [0xed, 0xa0, 0x80], [0xf4, 0x90, 0x80, 0x80]];
foreach (var prefix in prefixes)
{
    foreach (var tail in tails) byteInputs.Add(prefix.Concat(tail).ToArray());
    byteInputs.Add(prefix.Concat(Enumerable.Range(0, 256).Select(value => (byte)value)).ToArray());
}
foreach (var encoding in new System.Text.Encoding[] {
    new System.Text.UTF8Encoding(true), new System.Text.UnicodeEncoding(false, true),
    new System.Text.UnicodeEncoding(true, true), new System.Text.UTF32Encoding(false, true),
    new System.Text.UTF32Encoding(true, true) })
{
    var bytes = encoding.GetPreamble().Concat(encoding.GetBytes("{actions:[{}],metadata:{bookmarks:[{name:'日本語 🦀',time:'0'}]}}" )).ToArray();
    byteInputs.Add(bytes);
    for (var length = 0; length < Math.Min(12, bytes.Length); length++) byteInputs.Add(bytes[..length]);
}
for (var value = 0; value <= 255; value++)
{
    byteInputs.Add([(byte)value]);
    byteInputs.Add([(byte)value, 0x80, 0x80, 0x80]);
    byteInputs.Add([(byte)value, 0xbf, 0x41]);
}
var decodings = byteInputs.Select(bytes =>
{
    using var stream = new MemoryStream(bytes);
    using var reader = new StreamReader(stream);
    return new { Bytes = Convert.ToHexString(bytes), Text = reader.ReadToEnd() };
}).ToArray();
var serialFrames = new KeyframeCollection();
serialFrames.Add(new Keyframe(0, .2));
serialFrames.Add(new Keyframe(.3, .8));
serialFrames.Add(new Keyframe(.6, .2));
var serialAxes = new[] { "L0", "L1", "L2", "R0", "R1", "R2" }.Select(DeviceAxis.Parse).ToArray();
var serial = Enumerable.Range(0, 30).Select(tick =>
{
    var position = tick * .02;
    var index = Math.Max(0, serialFrames.SearchForIndexBefore(position));
    var value = serialFrames.Interpolate(index, position, InterpolationType.Pchip);
    var values = serialAxes.Select((axis, offset) => KeyValuePair.Create(axis, offset % 2 == 0 ? value : 1 - value)).ToArray();
    return new { Position = Bits(position), Offload = DeviceAxis.ToString(values), Device = DeviceAxis.ToString(values, 20) };
}).ToArray();
object document = args.Contains("--engine-only")
    ? new { Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94", Runtime = Environment.Version.ToString(), Engine = EngineFixtures.Generate() }
    : args.Contains("--wire-only")
    ? new { Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94", Runtime = Environment.Version.ToString(), Precision = precision, Wire = wire, NativeSerial = serial }
    : new { Upstream = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94", Runtime = Environment.Version.ToString(), Precision = precision, Collections = collections, Scripts = parsed, Csv = csv, Wire = wire, Decodings = decodings };
File.WriteAllText(output, JsonSerializer.Serialize(document, new JsonSerializerOptions { WriteIndented = false }));
Console.WriteLine($"Generated {collections.Length} keyframe collections, {parsed.Length} reader cases and {wire.Length} wire cases from upstream on .NET {Environment.Version}");

static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
static object Frame(Keyframe keyframe) => new { Position = Bits(keyframe.Position), Value = Bits(keyframe.Value) };
static object Resource(IScriptResource script) => script == null ? null : new
{
    script.Name, script.Source,
    Frames = script.Keyframes?.Select(Frame).ToArray(),
    Chapters = script.Chapters?.Select(chapter => new { chapter.Name, Start = Bits(chapter.StartPosition), End = Bits(chapter.EndPosition) }).ToArray(),
    Bookmarks = script.Bookmarks?.Select(bookmark => new { bookmark.Name, Position = Bits(bookmark.Position) }).ToArray()
};
static object Result(ScriptReaderResult result) => new
{
    result.Name, result.Source,
    Success = result.IsSuccess, MultiAxis = result.IsMultiAxis, Resource = Resource(result.Resource),
    Resources = result.Resources?.ToDictionary(pair => pair.Key.Name, pair => Resource(pair.Value))
};
