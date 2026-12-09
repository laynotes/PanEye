[CmdletBinding()]
param(
    [ValidateSet("x86_64", "aarch64")]
    [string]$Arch = "",
    [switch]$SkipBuild,
    [switch]$NoZip,
    [switch]$NoInstaller,
    [string]$SignThumbprint = "",
    [string]$TimestampUrl = "http://timestamp.digicert.com",
    [string]$IsccPath = "",
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Set-Location $RootDir

if ([string]::IsNullOrWhiteSpace($Arch)) {
    $procArch = $env:PROCESSOR_ARCHITECTURE
    if ($procArch -eq "ARM64") {
        $Arch = "aarch64"
    } else {
        $Arch = "x86_64"
    }
}

$Target = if ($Arch -eq "aarch64") {
    "aarch64-pc-windows-msvc"
} else {
    "x86_64-pc-windows-msvc"
}

function Get-CargoPackageVersion {
    param([string]$RootPath)
    $cargoToml = Get-Content -Raw -Encoding UTF8 (Join-Path $RootPath "Cargo.toml")
    $m = [regex]::Match($cargoToml, '\[workspace\.package\][\s\S]*?version\s*=\s*"([^"]+)"')
    if ($m.Success) { return $m.Groups[1].Value }
    return "0.1.0"
}

function Invoke-GitQuiet {
    param([string[]]$GitArgs)
    $gitCmd = Get-Command git -ErrorAction SilentlyContinue
    if (-not $gitCmd) { return "" }
    try {
        $out = (& $gitCmd.Source @GitArgs 2>$null | Out-String).Trim()
        if ($LASTEXITCODE -eq 0) { return $out }
    } catch {}
    return ""
}

function Extract-Semver {
    param([string]$Raw)
    if ([string]::IsNullOrWhiteSpace($Raw)) { return $null }
    $m = [regex]::Match($Raw.Trim(), '(?:^|/)v?(\d+\.\d+(?:\.\d+)?(?:-[0-9A-Za-z._-]+)?)$')
    if (-not $m.Success) { return $null }
    $ver = $m.Groups[1].Value
    $dashIdx = $ver.IndexOf('-')
    if ($dashIdx -ge 0) {
        $head = $ver.Substring(0, $dashIdx)
        $tail = $ver.Substring($dashIdx)
    } else {
        $head = $ver
        $tail = ""
    }
    if (($head.Split('.').Count) -eq 2) {
        $head = "$head.0"
    }
    return "$head$tail"
}

function Parse-NumericTuple {
    param([string]$Raw)
    if ([string]::IsNullOrWhiteSpace($Raw)) { return $null }
    $m = [regex]::Match($Raw.Trim(), '^(\d+)\.(\d+)(?:\.(\d+))?')
    if (-not $m.Success) { return $null }
    $maj = [int]$m.Groups[1].Value
    $min = [int]$m.Groups[2].Value
    $pat = if ($m.Groups[3].Success -and -not [string]::IsNullOrWhiteSpace($m.Groups[3].Value)) { [int]$m.Groups[3].Value } else { 0 }
    return @($maj, $min, $pat)
}

function Compare-TupleDesc {
    param([int[]]$A, [int[]]$B)
    for ($i = 0; $i -lt 3; $i++) {
        if ($A[$i] -ne $B[$i]) { return $B[$i].CompareTo($A[$i]) }
    }
    return 0
}

$FallbackVersion = Get-CargoPackageVersion -RootPath $RootDir
$BranchRef = if (-not [string]::IsNullOrWhiteSpace($Version)) {
    $Version.Trim()
} elseif (-not [string]::IsNullOrWhiteSpace($env:PANEYE_VERSION)) {
    $env:PANEYE_VERSION.Trim()
} else {
    $b = Invoke-GitQuiet @("symbolic-ref", "--quiet", "--short", "HEAD")
    if ([string]::IsNullOrWhiteSpace($b)) {
        $b = Invoke-GitQuiet @("describe", "--tags", "--exact-match")
    }
    if ([string]::IsNullOrWhiteSpace($b)) {
        $b = Invoke-GitQuiet @("rev-parse", "--short", "HEAD")
    }
    $b
}

$PkgVersion = if (-not [string]::IsNullOrWhiteSpace($BranchRef)) {
    $sv = Extract-Semver -Raw $BranchRef
    if ($sv) {
        $sv
    } else {
        $sanitized = ([regex]::Replace($BranchRef, '[^0-9A-Za-z._-]+', '-')).Trim('-')
        if (-not [string]::IsNullOrWhiteSpace($sanitized)) { $sanitized } else { $FallbackVersion }
    }
} else {
    $FallbackVersion
}

$BundleTuple = Parse-NumericTuple -Raw $PkgVersion
if ($null -eq $BundleTuple) {
    $refsOut = Invoke-GitQuiet @("for-each-ref", "--points-at", "HEAD", "--format=%(refname:short)")
    $best = $null
    if (-not [string]::IsNullOrWhiteSpace($refsOut)) {
        foreach ($line in ($refsOut -split "`r?`n")) {
            $cleaned = [regex]::Replace($line.Trim(), '^refs/(?:heads|remotes/[^/]+|tags)/', '')
            $cleaned = [regex]::Replace($cleaned, '^origin/', '')
            $sv = Extract-Semver -Raw $cleaned
            if ($sv) {
                $nt = Parse-NumericTuple -Raw $sv
                if ($null -ne $nt) {
                    if ($null -eq $best -or (Compare-TupleDesc -A $nt -B $best) -lt 0) {
                        $best = $nt
                    }
                }
            }
        }
    }
    if ($null -ne $best) {
        $BundleTuple = $best
    } else {
        $BundleTuple = Parse-NumericTuple -Raw $FallbackVersion
        if ($null -eq $BundleTuple) { $BundleTuple = @(0, 1, 0) }
    }
}

$BundleVersion = "{0}.{1}.{2}" -f $BundleTuple[0], $BundleTuple[1], $BundleTuple[2]
$env:PANEYE_VERSION = $BundleVersion

$IconFile = Join-Path $RootDir "assets\icon\PanEye.ico"
if (-not (Test-Path $IconFile)) {
    $PythonCmd = Get-Command python -ErrorAction SilentlyContinue
    if (-not $PythonCmd) {
        $PythonCmd = Get-Command py -ErrorAction SilentlyContinue
    }
    if ($PythonCmd) {
        Write-Host "==> Generating Windows icon ($IconFile)..."
        & $PythonCmd.Source (Join-Path $RootDir "scripts\generate-icon.py")
        if ($LASTEXITCODE -ne 0) {
            throw "generate-icon.py failed with exit code $LASTEXITCODE"
        }
    } else {
        Write-Warning "PanEye.ico not found and Python is unavailable; exe icon resource may be skipped."
    }
}

if (-not $SkipBuild) {
    $InstalledTargets = (& rustup target list --installed) 2>$null
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to run 'rustup target list --installed'. Ensure rustup is on PATH."
    }
    if (-not ($InstalledTargets -contains $Target)) {
        throw "Rust target '$Target' is not installed. Run: rustup target add $Target"
    }

    Write-Host "==> Building release binary for $Target..."
    & cargo build --release -p paneye-app --target $Target
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }
}

$ExeSrc = Join-Path $RootDir "target\$Target\release\paneye-app.exe"
if (-not (Test-Path $ExeSrc)) {
    $FallbackExe = Join-Path $RootDir "target\release\paneye-app.exe"
    if (Test-Path $FallbackExe) {
        $ExeSrc = $FallbackExe
    } else {
        throw "Built binary not found at $ExeSrc"
    }
}

$DistDir = Join-Path $RootDir "dist\windows"
$BundleName = "PanEye-$PkgVersion-windows-$Arch"
$PortableDir = Join-Path $DistDir $BundleName
$PortableExe = Join-Path $PortableDir "PanEye.exe"
$ZipPath = Join-Path $DistDir "$BundleName-portable.zip"

New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
if (Test-Path $PortableDir) {
    Remove-Item -Recurse -Force $PortableDir
}
New-Item -ItemType Directory -Force -Path $PortableDir | Out-Null

Write-Host "==> Assembling portable bundle at $PortableDir..."
Copy-Item -Force $ExeSrc $PortableExe
foreach ($DocFile in @("LICENSE", "README.md", "README.en.md")) {
    $SrcPath = Join-Path $RootDir $DocFile
    if (Test-Path $SrcPath) {
        Copy-Item -Force $SrcPath (Join-Path $PortableDir $DocFile)
    }
}

function Invoke-CodeSign {
    param(
        [string]$FilePath,
        [string]$Thumbprint,
        [string]$TsUrl
    )
    if ([string]::IsNullOrWhiteSpace($Thumbprint)) {
        return
    }
    $SignTool = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if (-not $SignTool) {
        throw "-SignThumbprint was supplied, but signtool.exe was not found on PATH (launch from VS Developer PowerShell or add Windows SDK bin)."
    }
    Write-Host "==> Signing $FilePath..."
    & $SignTool.Source sign /fd SHA256 /sha1 $Thumbprint /tr $TsUrl /td SHA256 $FilePath
    if ($LASTEXITCODE -ne 0) {
        throw "signtool failed with exit code $LASTEXITCODE"
    }
}

Invoke-CodeSign -FilePath $PortableExe -Thumbprint $SignThumbprint -TsUrl $TimestampUrl

if (-not $NoZip) {
    if (Test-Path $ZipPath) {
        Remove-Item -Force $ZipPath
    }
    Write-Host "==> Creating $ZipPath..."
    Compress-Archive -Path "$PortableDir\*" -DestinationPath $ZipPath -CompressionLevel Optimal
}

$SetupExePath = ""
if (-not $NoInstaller) {
    $ResolvedIscc = $IsccPath
    if ([string]::IsNullOrWhiteSpace($ResolvedIscc)) {
        $Cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
        if ($Cmd) {
            $ResolvedIscc = $Cmd.Source
        } else {
            $Candidates = @(
                "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
                "${env:ProgramFiles}\Inno Setup 6\ISCC.exe",
                "${env:LOCALAPPDATA}\Programs\Inno Setup 6\ISCC.exe"
            )
            foreach ($Candidate in $Candidates) {
                if (Test-Path $Candidate) {
                    $ResolvedIscc = $Candidate
                    break
                }
            }
        }
    }

    if (-not [string]::IsNullOrWhiteSpace($ResolvedIscc) -and (Test-Path $ResolvedIscc)) {
        $IssScript = Join-Path $PSScriptRoot "installer.iss"
        Write-Host "==> Building Inno Setup installer via $ResolvedIscc..."
        & $ResolvedIscc `
            "/DMyAppVersion=$PkgVersion" `
            "/DMyAppArch=$Arch" `
            "/DSourceDir=$PortableDir" `
            "/DOutputDir=$DistDir" `
            "/DIconFile=$IconFile" `
            $IssScript
        if ($LASTEXITCODE -ne 0) {
            throw "ISCC.exe failed with exit code $LASTEXITCODE"
        }
        $CandidateSetup = Join-Path $DistDir "$BundleName-setup.exe"
        if (Test-Path $CandidateSetup) {
            $SetupExePath = $CandidateSetup
            Invoke-CodeSign -FilePath $SetupExePath -Thumbprint $SignThumbprint -TsUrl $TimestampUrl
        }
    } else {
        Write-Host ""
        Write-Host "Note: Inno Setup 6 (ISCC.exe) not found; skipped setup .exe installer."
        Write-Host "Install it with: winget install JRSoftware.InnoSetup"
    }
}

Write-Host ""
Write-Host "=== Windows Packaging Complete ==="
Write-Host "Version      : $PkgVersion (file version $BundleVersion.0)"
Write-Host "Portable Dir : $PortableDir"
Write-Host ("Executable   : {0} ({1:N2} MB)" -f $PortableExe, ((Get-Item $PortableExe).Length / 1MB))
if (-not $NoZip -and (Test-Path $ZipPath)) {
    Write-Host ("Portable Zip : {0} ({1:N2} MB)" -f $ZipPath, ((Get-Item $ZipPath).Length / 1MB))
}
if (-not [string]::IsNullOrWhiteSpace($SetupExePath)) {
    Write-Host ("Installer    : {0} ({1:N2} MB)" -f $SetupExePath, ((Get-Item $SetupExePath).Length / 1MB))
}
