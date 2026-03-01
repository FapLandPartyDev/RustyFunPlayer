using System.Text.Json;

internal static class OrderingProbe
{
    private sealed record Input(int[] Ids, int[][] Matrix);
    internal static void Run(string input, string output)
    {
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input)) {
            var q = JsonSerializer.Deserialize<Input>(line);
            var calls = new List<int[]>();
            var comparer = Comparer<int>.Create((a, b) => { calls.Add([a, b]); return q.Matrix[a][b]; });
            int[] order = null; string error = null;
            try {
                order = q.Ids.Select((id, index) => (id, index)).OrderBy(item => item.id, comparer)
                    .Select(item => item.index).ToArray();
            }
            catch (Exception e) { error = e.GetType().Name; }
            writer.WriteLine(JsonSerializer.Serialize(new { Order = order, Error = error, Calls = calls }));
        }
    }
}
