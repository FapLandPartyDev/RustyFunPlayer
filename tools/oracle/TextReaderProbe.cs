using System.Text;
using System.Text.Json;
using MultiFunPlayer.Script;

internal static class TextReaderProbe
{
    private sealed record Input(int[] Bytes, int MaxChunk, int[] Requests, int[] ErrorCalls,
        int[] ZeroCalls, int? ErrorAt, bool FailCrossing, string[] Operations, bool Csv);
    private sealed record ByteRead(int Requested, int? Returned, int Position, string Error);
    private sealed record CharRead(int? Returned, ushort[] Chars, string Error, bool TailUntouched);
    private sealed class Source(Input input) : Stream
    {
        private readonly byte[] _bytes = input.Bytes.Select(value => checked((byte)value)).ToArray();
        internal int Consumed;
        internal List<ByteRead> Reads = [];
        public override int Read(byte[] buffer, int offset, int count)
        {
            var call = Reads.Count;
            if (input.ErrorCalls.Contains(call) || input.ErrorAt is int at &&
                (Consumed >= at || input.FailCrossing && (long)Consumed + count > at)) {
                Reads.Add(new(count, null, Consumed, "IOException"));
                throw new IOException("injected read failure");
            }
            var read = input.ZeroCalls.Contains(call) ? 0 : Math.Min(count, _bytes.Length - Consumed);
            if (input.MaxChunk > 0) read = Math.Min(read, input.MaxChunk);
            _bytes.AsSpan(Consumed, read).CopyTo(buffer.AsSpan(offset, read));
            Consumed += read;
            Reads.Add(new(count, read, Consumed, null));
            return read;
        }
        public override bool CanRead => true;
        public override bool CanSeek => false;
        public override bool CanWrite => false;
        public override long Length => _bytes.Length;
        public override long Position { get => Consumed; set => throw new NotSupportedException(); }
        public override void Flush() { }
        public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();
        public override void SetLength(long value) => throw new NotSupportedException();
        public override void Write(byte[] buffer, int offset, int count) => throw new NotSupportedException();
    }
    internal static void Run(string input, string output)
    {
        using var writer = new StreamWriter(output, false, new UTF8Encoding(false));
        foreach (var line in File.ReadLines(input)) {
            var q = JsonSerializer.Deserialize<Input>(line);
            using var source = new Source(q);
            if (q.Csv) {
                var result = CsvReader.Default.FromStream("fixture", "oracle", source);
                writer.WriteLine(JsonSerializer.Serialize(new {
                    Success = result.IsSuccess,
                    Frames = result.Resource?.Keyframes?.Select(frame => new {
                        Position = BitConverter.DoubleToUInt64Bits(frame.Position).ToString("x16"),
                        Value = BitConverter.DoubleToUInt64Bits(frame.Value).ToString("x16")
                    }).ToArray(), ByteReads = source.Reads, source.Consumed
                }));
                continue;
            }
            using var reader = new StreamReader(source, Encoding.UTF8);
            var reads = new List<CharRead>();
            for (var index = 0; index < q.Requests.Length; index++) {
                var count = q.Requests[index];
                if (q.Operations?.ElementAtOrDefault(index) == "Line") {
                    try {
                        var lineValue = reader.ReadLine();
                        reads.Add(new(lineValue?.Length, lineValue?.Select(c => (ushort)c).ToArray() ?? [], null, true));
                    }
                    catch (Exception error) { reads.Add(new(null, [], error.GetType().Name, true)); }
                    continue;
                }
                var buffer = Enumerable.Repeat('\ucccc', count).ToArray();
                try {
                    var read = reader.Read(buffer, 0, count);
                    reads.Add(new(read, buffer.Take(read).Select(c => (ushort)c).ToArray(), null,
                        buffer.AsSpan(read).IndexOfAnyExcept('\ucccc') < 0));
                }
                catch (Exception error) {
                    reads.Add(new(null, buffer.Select(c => (ushort)c).ToArray(), error.GetType().Name, true));
                }
            }
            writer.WriteLine(JsonSerializer.Serialize(new { Reads = reads, ByteReads = source.Reads, source.Consumed }));
        }
    }
}
