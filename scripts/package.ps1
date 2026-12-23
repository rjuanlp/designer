<#
.SYNOPSIS
Builds the Windows release package of Designer: a zip with the two
executables, the license, third-party notices and license texts, version
metadata and SHA-256 checksums.

.DESCRIPTION
Run from any directory. The package is written to target\package. Nothing is
published, uploaded or tagged. By default the working tree must be clean so
the package matches a commit; pass -AllowDirty to package local changes (the
version file then says so).

Third-party license texts are copied from each dependency's own source in
the Cargo registry, for every crate linked into either executable on
x86_64-pc-windows-msvc (normal dependencies, not build or dev ones). Some
crates publish no license file; when such a crate is under MIT, Apache-2.0 or BSL-1.0,
the package carries a generated notice with its authors and repository plus
the standard text from licenses\ (licenses/common in the package). Any other
crate without a text is listed as missing and the script fails unless
-AllowMissingLicenses is given: such a package must not be distributed until
the text is supplied.
#>
param(
    [switch]$AllowDirty,
    [switch]$AllowMissingLicenses
)
$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
$binaries = @('designer', 'designer-mcp')
# PE optional-header subsystem values.
$expectedSubsystem = @{ 'designer' = 2; 'designer-mcp' = 3 }  # 2 = GUI, 3 = console

function Invoke-Checked([string]$Exe, [string[]]$Arguments) {
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Exe $($Arguments -join ' ') failed ($LASTEXITCODE)" }
}

function Get-PeSubsystem([string]$Path) {
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    $pe = [System.BitConverter]::ToInt32($bytes, 0x3C)
    if ([System.Text.Encoding]::ASCII.GetString($bytes, $pe, 4) -ne "PE`0`0") {
        throw "$Path is not a PE image"
    }
    # The subsystem field is 68 bytes into the optional header, which starts
    # after the 4-byte signature and the 20-byte file header.
    return [System.BitConverter]::ToUInt16($bytes, $pe + 24 + 68)
}

$savedFlags = $env:CARGO_ENCODED_RUSTFLAGS
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $root
try {
    $status = (& git status --porcelain)
    $dirty = [bool]$status
    if ($dirty -and -not $AllowDirty) {
        throw "The working tree has uncommitted changes. Commit them or pass -AllowDirty."
    }
    $commit = (& git rev-parse --short=12 HEAD).Trim()

    # Keep the builder's folders (and user name) out of the executables: panic
    # locations are remapped and the PDB is referenced by file name only.
    $cargoHome = $env:CARGO_HOME
    if (-not $cargoHome) { $cargoHome = Join-Path $env:USERPROFILE '.cargo' }
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$env:USERPROFILE=home",
        "--remap-path-prefix=$cargoHome=cargo",
        "--remap-path-prefix=$root=designer",
        '-Clink-arg=/PDBALTPATH:%_PDB%'
    ) -join [char]0x1f
    Invoke-Checked 'cargo' (@('build', '--release', '--locked') + ($binaries | ForEach-Object { @('-p', $_) }))

    $metadata = (& cargo metadata --format-version 1 --locked --filter-platform $target) -join "`n" |
        ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
    $version = ($metadata.packages | Where-Object { $_.name -eq 'designer' }).version
    $name = "designer-$version-windows-x64"
    $packageDir = Join-Path $root 'target\package'
    $stage = Join-Path $packageDir $name
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    New-Item -ItemType Directory -Force (Join-Path $stage 'licenses') | Out-Null

    # Executables, checked for the expected subsystem: no console window for
    # the application, a console for the stdio MCP server.
    foreach ($binary in $binaries) {
        $exe = Join-Path $root "target\release\$binary.exe"
        $subsystem = Get-PeSubsystem $exe
        if ($subsystem -ne $expectedSubsystem[$binary]) {
            throw "$binary.exe has PE subsystem $subsystem, expected $($expectedSubsystem[$binary])"
        }
        $content = [System.Text.Encoding]::GetEncoding(28591).GetString([System.IO.File]::ReadAllBytes($exe))
        foreach ($private in @($env:USERPROFILE, $env:USERPROFILE.Replace('\', '/'))) {
            if ($content.IndexOf($private, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw "$binary.exe contains the builder's folder"
            }
        }
        Copy-Item $exe $stage
    }
    foreach ($file in @('LICENSE', 'README.md', 'THIRD_PARTY_NOTICES.md', 'CHANGELOG.md', 'SECURITY.md')) {
        Copy-Item (Join-Path $root $file) $stage
    }
    Copy-Item (Join-Path $root 'docs\LEEME.txt') $stage
    New-Item -ItemType Directory -Force (Join-Path $stage 'licenses\common') | Out-Null
    Copy-Item (Join-Path $root 'licenses\*.txt') (Join-Path $stage 'licenses\common')

    # Crates linked into the executables: walk normal dependencies from the
    # two binary packages through the resolved graph.
    $nodes = @{}
    foreach ($node in $metadata.resolve.nodes) { $nodes[$node.id] = $node }
    $packages = @{}
    foreach ($package in $metadata.packages) { $packages[$package.id] = $package }
    $workspace = @{}
    foreach ($id in $metadata.workspace_members) { $workspace[$id] = $true }
    $queue = New-Object System.Collections.Generic.Queue[string]
    $seen = @{}
    foreach ($package in $metadata.packages) {
        if ($binaries -contains $package.name -and $workspace.ContainsKey($package.id)) {
            $queue.Enqueue($package.id)
        }
    }
    while ($queue.Count -gt 0) {
        $id = $queue.Dequeue()
        if ($seen.ContainsKey($id)) { continue }
        $seen[$id] = $true
        foreach ($dep in $nodes[$id].deps) {
            $normal = $dep.dep_kinds | Where-Object { $null -eq $_.kind }
            if ($normal) { $queue.Enqueue($dep.pkg) }
        }
    }

    if ($seen.Keys | Where-Object { $packages[$_].name -in @('gpui', 'vello_shaders', 'vello_encoding') }) {
        Copy-Item (Join-Path $root 'vendor\README.md') (Join-Path $stage 'licenses\patches-README.md')
    }

    $rows = @()
    $missing = @()
    $generated = @()
    $licensePattern = '^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)'
    foreach ($id in ($seen.Keys | Sort-Object)) {
        if ($workspace.ContainsKey($id)) { continue }
        $package = $packages[$id]
        $dir = Split-Path $package.manifest_path
        $folder = "$($package.name)-$($package.version)"
        $texts = @(Get-ChildItem -LiteralPath $dir -File | Where-Object { $_.Name -match $licensePattern })
        if ($package.license_file) {
            $extra = Join-Path $dir $package.license_file
            if ((Test-Path $extra) -and -not ($texts | Where-Object { $_.FullName -eq (Resolve-Path $extra).Path })) {
                $texts += Get-Item $extra
            }
        }
        if ($texts.Count -gt 0) {
            $destination = Join-Path $stage "licenses\$folder"
            New-Item -ItemType Directory -Force $destination | Out-Null
            foreach ($text in $texts) { Copy-Item $text.FullName $destination }
            $where = "licenses/$folder"
        } elseif ($package.license -match 'MIT|Apache-2\.0|BSL-1\.0') {
            # No text in the crate: name its holders and point at the
            # standard text, which is what these licenses require.
            $destination = Join-Path $stage "licenses\$folder"
            New-Item -ItemType Directory -Force $destination | Out-Null
            Set-Content -Encoding utf8 (Join-Path $destination 'NOTICE-GENERATED.txt') @(
                "$($package.name) $($package.version)",
                "License: $($package.license)",
                "Copyright holders (crate authors): $(($package.authors) -join ', ')",
                "Source: $($package.repository)",
                '',
                'The crate publishes no license file. Its license terms are the',
                'standard texts in ../common (MIT.txt, Apache-2.0.txt,',
                'BSL-1.0.txt), with the copyright holders above.'
            )
            $where = "licenses/$folder (standard text)"
            $generated += $folder
        } else {
            $missing += $folder
            $where = 'MISSING'
        }
        $license = $package.license
        if (-not $license) { $license = "see $($package.license_file)" }
        $rows += "| $($package.name) | $($package.version) | $license | $where |"
    }
    $inventory = @(
        '# Third-party licenses',
        '',
        "Crates linked into designer.exe and designer-mcp.exe ($target), generated",
        "from Cargo.lock by scripts/package.ps1. Each row's folder holds the license",
        'files shipped in that crate''s source. See THIRD_PARTY_NOTICES.md.',
        '',
        '| Crate | Version | License | Texts |',
        '| --- | --- | --- | --- |'
    ) + $rows
    Set-Content -Encoding utf8 (Join-Path $stage 'THIRD_PARTY_LICENSES.md') $inventory
    if ($missing.Count -gt 0) {
        Write-Warning "No license file found for: $($missing -join ', ')"
        if (-not $AllowMissingLicenses) {
            throw 'Some crates have no license text; supply it before distributing (or pass -AllowMissingLicenses for a local package).'
        }
    }

    $rustc = (& rustc -V).Trim()
    $dirtyText = 'no'
    if ($dirty) { $dirtyText = 'yes (built with -AllowDirty)' }
    Set-Content -Encoding utf8 (Join-Path $stage 'VERSION.txt') @(
        "Designer $version",
        "Commit: $commit",
        "Uncommitted changes: $dirtyText",
        "Target: $target",
        "Compiler: $rustc",
        "Built: $((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))",
        "Crates: $($rows.Count) third-party"
    )

    # Some crates ship files dated 1970, which a zip cannot store.
    $now = Get-Date
    Get-ChildItem -LiteralPath $stage -Recurse -File | ForEach-Object { $_.LastWriteTime = $now }

    # Checksums of every file in the package, then of the zip itself.
    $sums = Get-ChildItem -LiteralPath $stage -Recurse -File | Sort-Object FullName | ForEach-Object {
        $relative = $_.FullName.Substring($stage.Length + 1).Replace('\', '/')
        "$((Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLowerInvariant())  $relative"
    }
    Set-Content -Encoding ascii (Join-Path $stage 'SHA256SUMS.txt') $sums

    $zip = Join-Path $packageDir "$name.zip"
    if (Test-Path $zip) { Remove-Item -Force $zip }
    Compress-Archive -Path $stage -DestinationPath $zip
    $zipHash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
    Set-Content -Encoding ascii "$zip.sha256" "$zipHash  $name.zip"
    Write-Output "Package: $zip"
    Write-Output "SHA-256: $zipHash"
    Write-Output "Third-party crates: $($rows.Count); standard text: $($generated.Count); missing: $($missing.Count)"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $savedFlags
    Pop-Location
}
