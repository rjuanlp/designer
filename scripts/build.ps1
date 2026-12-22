<#
.SYNOPSIS
Builds the two release executables and deletes everything else Cargo leaves
in target, which grows to tens of gigabytes.

.DESCRIPTION
Run from any directory. target\release\designer.exe,
target\release\designer-mcp.exe and target\package are kept. Nothing is deleted
unless both executables were built. The next build starts from nothing and
takes several minutes; pass -KeepCache while changing code to skip the
cleaning.
#>
param([switch]$KeepCache)
$ErrorActionPreference = 'Stop'
$binaries = @('designer.exe', 'designer-mcp.exe')
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$target = Join-Path $root 'target'
$release = Join-Path $target 'release'

# Files and folders of the target folder that are not kept.
function Get-Leftover {
    Get-ChildItem -Force -LiteralPath $target |
        Where-Object { $_.Name -notin 'release', 'package', 'CACHEDIR.TAG' }
    Get-ChildItem -Force -LiteralPath $release | Where-Object { $_.Name -notin $binaries }
}

Push-Location $root
try {
    # Always this folder, whatever the environment says.
    & cargo build --release --locked --target-dir $target -p designer -p designer-mcp
    if ($LASTEXITCODE -ne 0) { throw "The build failed ($LASTEXITCODE). Nothing was deleted." }
    foreach ($binary in $binaries) {
        if (-not (Test-Path -LiteralPath (Join-Path $release $binary) -PathType Leaf)) {
            throw "$binary is missing. Nothing was deleted."
        }
    }
    if ($KeepCache) { return }

    if (-not (Test-Path -LiteralPath (Join-Path $target 'CACHEDIR.TAG'))) {
        throw "$target does not look like a Cargo folder. Nothing was deleted."
    }
    foreach ($folder in $target, $release) {
        if ((Get-Item -Force -LiteralPath $folder).Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "$folder is a link to another folder. Nothing was deleted."
        }
    }
    if (Get-Process cargo, rustc -ErrorAction SilentlyContinue) {
        throw 'Another build is running. Nothing was deleted; try again when it ends.'
    }

    $drive = Get-PSDrive -Name $target.Substring(0, 1)
    $before = $drive.Free
    # Something open in the editor should not keep the rest from going.
    Get-Leftover | Remove-Item -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
    $freed = ((Get-PSDrive -Name $drive.Name).Free - $before) / 1GB
    foreach ($binary in $binaries) {
        $file = Get-Item -LiteralPath (Join-Path $release $binary)
        '{0}  {1:N1} MB' -f $file.FullName, ($file.Length / 1MB)
    }
    'Freed {0:N1} GB' -f $freed
    $left = @(Get-Leftover)
    if ($left) { Write-Warning "In use and not deleted: $($left.Name -join ', ')" }
} finally { Pop-Location }
