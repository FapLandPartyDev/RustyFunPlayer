[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][ValidateRange(1, 2147483647)][int]$TargetProcessId,
    [Parameter(Mandatory = $true)][ValidatePattern('^[a-z][a-z0-9-]*$')][string]$State,
    [Parameter(Mandatory = $true)][string]$OutputDirectory,
    [Parameter(Mandatory = $true)][string]$ReleaseArchive,
    [Parameter(Mandatory = $true)][string]$StateEvidence,
    [ValidatePattern('^[0-9a-fA-F]+$')][string]$WindowHandle,
    [ValidateRange(1, 300)][int]$TimeoutSeconds = 90,
    [string]$Dotnet = 'dotnet'
)

$ErrorActionPreference = 'Stop'
$output = [IO.Path]::GetFullPath($OutputDirectory).TrimEnd('\')
$archive = (Resolve-Path -LiteralPath $ReleaseArchive).Path
$stateFile = (Resolve-Path -LiteralPath $StateEvidence).Path
$assembly = Join-Path $PSScriptRoot 'bin\Release\net9.0-windows\WindowReference.dll'
$failure = "$output.failure.json"
$stdout = "$output.stdout.txt"
$stderr = "$output.stderr.txt"
$lock = "$output.lock"
foreach ($path in @($output, $failure, $stdout, $stderr, $lock)) {
    if (Test-Path -LiteralPath $path) { throw "Evidence path already exists: $path" }
}
[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($output)) | Out-Null

# Windows paths cannot contain quotes. These particular arguments also never
# end in a backslash, avoiding Windows argv's trailing-backslash quote rule.
$arguments = @($assembly, "$TargetProcessId", $State, $output, $archive, $stateFile)
if ($WindowHandle) { $arguments += $WindowHandle }
$quoted = foreach ($argument in $arguments) {
    if ($argument.Contains('"') -or $argument.EndsWith('\')) { throw 'Invalid capture argument' }
    '"' + $argument + '"'
}
$capture = $null
$stdoutFile = $null
$stderrFile = $null
# Reserve this evidence name before redirecting shared sidecars. Keep the lock
# file as a record even after exit; every retry uses a new output directory.
# A losing invocation fails here, outside the failure-record catch below.
$lease = [IO.File]::Open($lock, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
try {
    # Own the Process from creation. Windows PowerShell5.1's Start-Process can
    # return an ID-only wrapper that loses a fast child's native exit status.
    $capture = [Diagnostics.Process]::new()
    $capture.StartInfo.FileName = $Dotnet
    $capture.StartInfo.Arguments = $quoted -join ' '
    $capture.StartInfo.UseShellExecute = $false
    $capture.StartInfo.CreateNoWindow = $true
    $capture.StartInfo.RedirectStandardOutput = $true
    $capture.StartInfo.RedirectStandardError = $true
    $stdoutFile = [IO.File]::Open($stdout, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
    $stderrFile = [IO.File]::Open($stderr, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
    if (-not $capture.Start()) { throw 'Capture process failed to start' }
    $stdoutCopy = $capture.StandardOutput.BaseStream.CopyToAsync($stdoutFile)
    $stderrCopy = $capture.StandardError.BaseStream.CopyToAsync($stderrFile)
    if (-not $capture.WaitForExit($TimeoutSeconds * 1000)) {
        # Only the tool is terminated. Leave the original application running.
        $capture.Kill()
        if (-not $capture.WaitForExit(5000)) { throw 'Capture process did not exit after termination' }
        throw "Capture timed out after $TimeoutSeconds seconds"
    }
    if (-not [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($stdoutCopy, $stderrCopy), 5000)) {
        throw 'Capture output streams did not close'
    }
    $code = $capture.ExitCode
    if ($null -eq $code) { throw 'Capture exit code is unavailable' }
    if ($code -ne 0) { throw "Capture failed with exit code $code; see $stderr" }
    if (-not (Test-Path -LiteralPath (Join-Path $output 'manifest.json'))) { throw 'Capture manifest missing' }
    if (Test-Path -LiteralPath $failure) { throw 'Capture has a failure record' }
}
catch {
    $record = @{ State = $State; CapturedUtc = [DateTimeOffset]::UtcNow.ToString('o'); Error = $_.ToString() }
    $bytes = [Text.UTF8Encoding]::new($false).GetBytes(($record | ConvertTo-Json))
    $recordFile = [IO.File]::Open($failure, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try { $recordFile.Write($bytes, 0, $bytes.Length) }
    finally { $recordFile.Dispose() }
    throw
}
finally {
    if ($capture) { $capture.Dispose() }
    if ($stdoutFile) { $stdoutFile.Dispose() }
    if ($stderrFile) { $stderrFile.Dispose() }
    $lease.Dispose()
}
