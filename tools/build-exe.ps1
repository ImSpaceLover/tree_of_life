#!/usr/bin/env pwsh
<#
.SYNOPSIS
Builds the Windows game (TreeOfLife.exe) in one command.

.DESCRIPTION
Mirrors .github/workflows/windows-build.yml:
  1. cargo build --release -p tree_of_life_gd (the GDExtension DLL),
  2. finds the Godot editor automatically (H3_GODOT, the ~/.cache layout used by
     tools/screenshots.sh, PATH, then common install folders), downloading and
     installing the export templates when they are missing,
  3. imports the project and exports it headless to build/windows/TreeOfLife.exe,
  4. copies tree_of_life_gd.dll next to the exe so the game finds it.
With -Zip it also packs build/windows into TreeOfLife-windows.zip, like CI.

.EXAMPLE
tools/build-exe.ps1
.EXAMPLE
tools/build-exe.ps1 -Zip
.EXAMPLE
tools/build-exe.ps1 -Godot "C:\somewhere\Godot_v4.7.2-stable_win64_console.exe"
#>
[CmdletBinding()]
param(
    [string]$Godot,
    [string]$Version,
    [switch]$Zip,
    [switch]$SkipCargo,
    [switch]$NoDownload
)

$ErrorActionPreference = "Stop"
$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
Set-Location $root

function Say([string]$Message) {
    Write-Host "[build-exe] $Message"
}

function Run([string]$What, [scriptblock]$Action) {
    Say $What
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "$What failed (exit $LASTEXITCODE)"
    }
}

# --- Godot version: the one CI builds with, unless overridden -----------------
if (-not $Version) {
    $yml = Get-Content ".github/workflows/windows-build.yml" -Raw
    if ($yml -match 'GODOT_VERSION:\s*"([^"]+)"') {
        $Version = $Matches[1]
    }
    else {
        $Version = "4.7.2"
        Say "warning: could not read GODOT_VERSION from the workflow; using $Version"
    }
}
Say "Godot version $Version"

# --- Find the Godot editor -----------------------------------------------------
function Find-Godot {
    param([string]$Version)
    # 1. explicit -Godot (file or a folder holding the executable)
    if ($Godot) {
        if (Test-Path $Godot -PathType Leaf) { return (Resolve-Path $Godot).Path }
        if (Test-Path $Godot -PathType Container) {
            $hit = Get-ChildItem $Godot -Filter "Godot_v*$Version*.exe" -ErrorAction SilentlyContinue |
                Where-Object { $_.Name -notlike "*templates*" } |
                Sort-Object { $_.Name -notlike "*_console*" } | Select-Object -First 1
            if ($hit) { return $hit.FullName }
        }
        throw "-Godot points at neither an executable nor a folder with one: $Godot"
    }
    # 2. $env:H3_GODOT
    if ($env:H3_GODOT) {
        if (Test-Path $env:H3_GODOT) { return (Resolve-Path $env:H3_GODOT).Path }
        Say "warning: H3_GODOT points nowhere: $($env:H3_GODOT)"
    }
    # 3. the cache layout tools/screenshots.sh uses, prefer the console build
    $cache = Join-Path $HOME ".cache/tree_of_life/godot-$Version/editor"
    if (Test-Path $cache) {
        $hit = Get-ChildItem $cache -Filter "*_console.exe" -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if (-not $hit) {
            $hit = Get-ChildItem $cache -Filter "Godot*.exe" -ErrorAction SilentlyContinue |
                Select-Object -First 1
        }
        if ($hit) { return $hit.FullName }
    }
    # 4. PATH
    $hit = Get-Command "godot*" -CommandType Application -ErrorAction SilentlyContinue |
        Where-Object { $_.Source -notlike "*WindowsApps*" } | Select-Object -First 1
    if ($hit) { return $hit.Source }
    # 5. common install folders
    foreach ($dir in @(
            "$env:LOCALAPPDATA\Programs",
            "$env:USERPROFILE\scoop\apps",
            "$env:USERPROFILE\Downloads",
            "$env:USERPROFILE\Desktop",
            "C:\Program Files",
            "C:\Program Files (x86)"
        )) {
        $hit = Get-ChildItem $dir -Recurse -Depth 2 -Filter "Godot_v$Version*.exe" -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if ($hit) { return $hit.FullName }
    }
    return $null
}

$exe = Find-Godot $Version
if (-not $exe) {
    throw @"
No Godot $Version editor found. Install it or point at it:
  tools/build-exe.ps1 -Godot "C:\path\to\Godot_v$Version-stable_win64_console.exe"
or set `$env:H3_GODOT once and then just run this script.
"@
}
Say "Using $exe"

# --- Export templates ----------------------------------------------------------
$templates = Join-Path $env:APPDATA "Godot/export_templates/$Version.stable"
if (-not (Test-Path $templates)) {
    if ($NoDownload) {
        throw "Export templates for $Version are not installed ($templates). Re-run without -NoDownload."
    }
    Say "Export templates missing; downloading them once"
    $tmp = Join-Path ([System.IO.Path]::GetTempPath()) "h3-templates-$Version"
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    $url = "https://github.com/godotengine/godot/releases/download/$Version-stable/Godot_v${Version}-stable_export_templates.tpz"
    Invoke-WebRequest "$url" -OutFile (Join-Path $tmp "templates.zip")
    Expand-Archive (Join-Path $tmp "templates.zip") -DestinationPath (Join-Path $tmp "tpz") -Force
    New-Item -ItemType Directory -Force -Path $templates | Out-Null
    Copy-Item (Join-Path $tmp "tpz/templates/*") -Destination $templates -Recurse -Force
    Remove-Item $tmp -Recurse -Force
    Say "Templates installed in $templates"
}

# --- Build the Rust side -------------------------------------------------------
if (-not $SkipCargo) {
    Run "cargo build --release -p tree_of_life_gd" { cargo build --release -p tree_of_life_gd }
}
$dll = "target/release/tree_of_life_gd.dll"
if (-not (Test-Path $dll)) {
    throw "Built library not found at $dll; run without -SkipCargo"
}

# --- Export --------------------------------------------------------------------
New-Item -ItemType Directory -Force -Path "build/windows" | Out-Null
# Import first, like CI: the editor may complain about the missing debug
# library, but the export only needs the release one.
& $exe --headless --path godot --import 2>&1 | Out-Null
Run "Godot export (Windows Desktop)" {
    & $exe --headless --path godot --export-release "Windows Desktop" ../build/windows/TreeOfLife.exe
}
if (-not (Test-Path "build/windows/TreeOfLife.exe")) {
    throw "Export did not produce build/windows/TreeOfLife.exe"
}
# The game looks for its extension next to the exe.
if (-not (Test-Path "build/windows/tree_of_life_gd.dll")) {
    Copy-Item $dll "build/windows/"
}

# --- Optional zip, like CI -----------------------------------------------------
if ($Zip) {
    Say "Zipping build/windows"
    Compress-Archive -Path "build/windows/*" -DestinationPath "TreeOfLife-windows.zip" -Force
    Say "TreeOfLife-windows.zip"
}

Say "Done:"
Get-ChildItem "build/windows" | ForEach-Object {
    Say ("  {0}  {1:N1} MB" -f $_.Name, ($_.Length / 1MB))
}