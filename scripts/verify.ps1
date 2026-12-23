param([switch]$Gpu)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $commands = @(
        @('fmt', '--all', '--', '--check'),
        @('clippy', '--workspace', '--all-targets', '--all-features', '--locked', '--', '-D', 'warnings'),
        @('test', '--workspace', '--all-targets', '--all-features', '--locked'),
        # The application is on designer-ui; this keeps GPUI working too.
        @('clippy', '-p', 'designer', '--no-default-features', '--features', 'gpui-engine', '--all-targets', '--locked', '--', '-D', 'warnings'),
        @('test', '-p', 'designer', '--no-default-features', '--features', 'gpui-engine', '--all-targets', '--locked'),
        @('test', '--workspace', '--doc', '--locked'),
        @('doc', '--workspace', '--no-deps', '--locked')
    )
    $previousRustdocFlags = $env:RUSTDOCFLAGS
    try {
        $env:RUSTDOCFLAGS = '-D warnings'
        foreach ($arguments in $commands) {
            & cargo @arguments
            if ($LASTEXITCODE -ne 0) { throw "cargo $arguments failed ($LASTEXITCODE)" }
        }
        if ($Gpu) {
            # One at a time: the NVIDIA driver can lock up when several threads
            # open the card at once, with Vulkan and Direct3D.
            & cargo test --locked -p designer-render --test document_contract --test export_contract -- --ignored --test-threads=1
            if ($LASTEXITCODE -ne 0) { throw 'Text/image GPU contract test failed.' }
            & cargo run --locked -p designer-render --example gpu_probe
            if ($LASTEXITCODE -ne 0) { throw 'GPU smoke test failed.' }
            & cargo test --locked -p designer-gpu-bridge -- --ignored --test-threads=1
            if ($LASTEXITCODE -ne 0) { throw 'GPU bridge contract tests failed.' }
            & cargo run --locked -p designer-gpu-bridge --example composited_probe -- --frames 300
            if ($LASTEXITCODE -ne 0) { throw 'Composited probe failed.' }
        }
    } finally { $env:RUSTDOCFLAGS = $previousRustdocFlags }
} finally { Pop-Location }

