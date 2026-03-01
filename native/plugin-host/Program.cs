using Rfp.PluginHost;

try
{
    await RuntimeControl.RunAsync().ConfigureAwait(false);
    return 0;
}
catch (Exception exception)
{
    await Console.Error.WriteLineAsync(exception.ToString()).ConfigureAwait(false);
    return 1;
}
