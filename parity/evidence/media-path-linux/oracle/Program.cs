using System.Text.Json;
using System.Text.RegularExpressions;
using System.Web;

var scenarios = new (string Name, string Path, Rule[] Rules)[]
{
    ("ordered cascade", "https://catalog.example/Movies%2FPart+One.mp4",
        [new Decode("http_utility_url_decode"), new Find("https://catalog.example", "/gallery")]),
    ("order matters", "https://catalog.example/Movies%2FPart+One.mp4",
        [new Find("/Movies/Part One", "/local"), new Decode("http_utility_url_decode")]),
    ("literal repetition and ignored case", "D:/MOVIES/Movie.MKV/MOVIE.mkv",
        [new Find("movie.mkv", "script.mp4", false)]),
    ("ordinal sigma and Turkish I", "/Video/σ/ς/ı/I/K/K",
        [new Find("Σ", "s", false), new Find("i", "x", false), new Find("k", "c", false)]),
    ("literal empty is inert", "/gallery/clip.mp4", [new Find("", "x")]),
    ("invalid regular expression is inert", "/gallery/clip.mp4", [new Find("[", "x", true, true)]),
    ("numbered replacement", "https://video.example/watch/1234.mp4",
        [new Find(@"^https://video\.example/watch/(\d+)\.mp4$", "/media/$1.wav", true, true)]),
    ("named and numbered slots", "/gallery/part/12.mp4",
        [new Find(@"(?<clip>part)/(\d+)\.mp4", "${clip}-$1-$2-$$-$3", true, true)]),
    ("all context substitutions", "/old/clip.mp4",
        [new Find("(old)", "$`-$&-$'-$+-$0-$_", true, true)]),
    ("unmatched capture is empty", "/video/clip",
        [new Find(@"(clip)(\d+)?", "$1,$2,$+", true, true)]),
    ("lookbehind", "/gallery/clips/42.mp4",
        [new Find(@"(?<=/clips/)\d+(?=\.mp4)", "full", true, true)]),
    ("backreference in pattern", "Stash/Stash/123.mp4",
        [new Find(@"(Stash)/\1", "Library", true, true)]),
    ("case-insensitive regex", "/directory/CLIP.MP4",
        [new Find("(clip)\\.mp4", "$1.wav", false, true)]),
    ("regex zero-width", "/video/clip", [new Find("(?=/)", ".", true, true)]),
    ("URI malformed percent and plus", "/clips/%2F%C3%A9%ZZ%FF+%25", [new Decode("uri_unescape_data_string")]),
    ("form URL UTF-8 and percent-u", "/clips/A+%C3%A9+%uD83D%uDE10%2B%FF%80%ZZ", [new Decode("http_utility_url_decode")]),
    ("form URL unpaired surrogate", "/clips/%uD800+%2B", [new Decode("http_utility_url_decode")]),
    ("HTML entities and invalid scalars", "/clips/&amp;&#x1F610;&#  +65 ;&nbsp;&apos;&NotEqualTilde;&#xD800;&amp;lt;", [new Decode("http_utility_html_decode")]),
    ("HTML malformed entity followed by valid", "/clips/&bad&amp;&lt", [new Decode("http_utility_html_decode")]),
};
var rows = scenarios.Select(scenario => new
{
    name = scenario.Name,
    path = scenario.Path,
    rules = scenario.Rules.Select(rule => rule.Settings),
    expected = scenario.Rules.Aggregate(scenario.Path, (path, rule) => rule.Apply(path))
});
Console.WriteLine(JsonSerializer.Serialize(rows, new JsonSerializerOptions { WriteIndented = true }));

abstract record Rule
{
    public abstract object Settings { get; }
    public abstract string Apply(string text);
}
record Find(string FindText, string Replace, bool MatchCase = true, bool RegexMode = false) : Rule
{
    public override object Settings => new {
        kind = "find_replace", find = FindText, replace = Replace,
        match_case = MatchCase, use_regular_expressions = RegexMode
    };

    public override string Apply(string text)
    {
        try
        {
            return RegexMode
                ? Regex.Replace(text, FindText, Replace, MatchCase ? RegexOptions.None : RegexOptions.IgnoreCase)
                : FindText == ""
                    ? text
                    : text.Replace(FindText, Replace, MatchCase ? StringComparison.Ordinal : StringComparison.OrdinalIgnoreCase);
        }
        catch (ArgumentException)
        {
            return text;
        }
    }
}
record Decode(string Method) : Rule
{
    public override object Settings => new { kind = "decode", decode_type = Method };
    public override string Apply(string text) => Method switch
    {
        "uri_unescape_data_string" => Uri.UnescapeDataString(text),
        "http_utility_html_decode" => HttpUtility.HtmlDecode(text),
        "http_utility_url_decode" => HttpUtility.UrlDecode(text),
        _ => throw new ArgumentException(nameof(Method))
    };
}
