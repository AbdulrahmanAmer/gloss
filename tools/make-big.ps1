# Writes a Markdown file of about <bytes> (default 2 MB) by repeating a source file under numbered headings.
# Usage: powershell -File tools/make-big.ps1 <source.md> <out.md> [bytes]
# The source is read as UTF-8. The result is UTF-8 with no byte order mark and with the line ends of the source.
# Prints one line: <out.md> <size> bytes <n> copies
param([string]$Source, [string]$Out, [long]$Bytes = 2097152)
$ErrorActionPreference = 'Stop'
if (-not $Source -or -not $Out) {
    Write-Output 'Usage: powershell -File tools/make-big.ps1 <source.md> <out.md> [bytes]'
    exit 2
}
$utf8 = New-Object Text.UTF8Encoding $false
# A path that is not a full path is taken from the folder the tool is called from.
$from = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Source)
$to = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
$body = $utf8.GetString([IO.File]::ReadAllBytes($from))
# A top heading of the source ("# " at the start of a line) becomes a level 3 heading, under the "## Copy n" of its copy.
$body = [regex]::Replace($body, '(?<![^\n\r\u2028\u2029])# ', '### ')
$bodySize = [long]$utf8.GetByteCount($body)
$head = "# Big file (generated for the 2 MB check)`n`n"
$text = New-Object Text.StringBuilder
[void]$text.Append($head)
$size = [long]$utf8.GetByteCount($head)
$copies = 0
while ($size -lt $Bytes) {
    $copies++
    $lead = "`n`n## Copy $copies`n`n"
    [void]$text.Append($lead).Append($body)
    $size += $utf8.GetByteCount($lead) + $bodySize
}
[IO.File]::WriteAllText($to, $text.ToString(), $utf8)
Write-Output "$Out $size bytes $copies copies"
