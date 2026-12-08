[CmdletBinding()]
param([string] $OutputDirectory)

$ErrorActionPreference = 'Stop'
if ($OutputDirectory) {
    $OutputDirectory = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
}
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $metadata = cargo metadata --no-deps --locked --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Could not read the Cargo package version.' }
    $package = ($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'midway-helper'

    $messages = cargo build --release --locked --package $package.name --message-format=json-render-diagnostics
    if ($LASTEXITCODE -ne 0) { throw 'The release build failed.' }
    $binary = $messages | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object {
        $_.reason -eq 'compiler-artifact' -and $_.package_id -eq $package.id -and $_.executable
    } | Select-Object -Last 1 -ExpandProperty executable
    if (-not $binary -or [IO.Path]::GetExtension($binary) -ne '.exe') {
        throw 'Cargo did not produce a Windows executable.'
    }

    if (-not $OutputDirectory) { $OutputDirectory = Split-Path -Parent $binary }
    [void][IO.Directory]::CreateDirectory($OutputDirectory)
    $destination = Join-Path $OutputDirectory "$($package.name)-v$($package.version).exe"
    Copy-Item -LiteralPath $binary -Destination $destination
    (Get-Item -LiteralPath $destination).FullName
} finally {
    Pop-Location
}
