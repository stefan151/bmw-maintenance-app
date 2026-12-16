param([Parameter(Mandatory)][string]$TargetDir)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$cache = Join-Path $TargetDir 'runtime-downloads'
$stage = Join-Path $repo 'src-tauri\x5-runtime'
New-Item -ItemType Directory -Path $cache,$stage -Force | Out-Null

function Get-VerifiedArchive([string]$Url, [string]$Filename, [string]$Sha256) {
    $path = Join-Path $cache $Filename
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        $download = "$path.download"
        & curl.exe -fLsS --retry 2 --max-time 180 -o $download $Url
        if ($LASTEXITCODE -ne 0) { throw "Official runtime download failed: $Filename" }
        if ((Get-FileHash -LiteralPath $download).Hash -ne $Sha256) { throw "Wrong runtime hash: $Filename" }
        Move-Item -LiteralPath $download -Destination $path
    }
    if ((Get-FileHash -LiteralPath $path).Hash -ne $Sha256) { throw "Wrong cached runtime hash: $Filename" }
    $path
}

$pythonZip = Get-VerifiedArchive 'https://www.python.org/ftp/python/3.13.17/python-3.13.17-embed-amd64.zip' 'python-3.13.17-embed-amd64.zip' '9e35319bffedab8b36ad44d8f377cb4f1733bcec257a0b6d04d94f01486ddb38'
$nodeZip = Get-VerifiedArchive 'https://nodejs.org/dist/v24.22.0/node-v24.22.0-win-x64.zip' 'node-v24.22.0-win-x64.zip' 'f9683a19877e12a9b167305c8db71040d812876359de21f0d2e97c3f321f80c3'

Add-Type -AssemblyName System.IO.Compression.FileSystem
$pythonStage = Join-Path $stage 'python'
$nodeStage = Join-Path $stage 'node'
New-Item -ItemType Directory -Path $pythonStage,$nodeStage -Force | Out-Null
[System.IO.Compression.ZipFile]::ExtractToDirectory($pythonZip, $pythonStage, $true)
$archive = [System.IO.Compression.ZipFile]::OpenRead($nodeZip)
try {
    foreach ($file in @('node.exe','LICENSE')) {
        $entry = $archive.GetEntry("node-v24.22.0-win-x64/$file")
        if (-not $entry) { throw "Missing Node runtime file: $file" }
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $nodeStage $file), $true)
    }
} finally { $archive.Dispose() }
foreach ($script in @('bmw_coding_library.py','inspect-bmw-definitions.py','library_workbench.py','factory_programs.py','factory_profiles.json','recording_store.py')) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $script) -Destination $pythonStage -Force
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'factory_jobs.cjs') -Destination $nodeStage -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'maintenance_store.py') -Destination $pythonStage -Force
Copy-Item -LiteralPath (Join-Path $repo 'database\maintenance-schema.sql') -Destination $pythonStage -Force
Copy-Item -LiteralPath (Join-Path $repo 'vendor\bmweb\app\renderer\core\bestvm') -Destination $nodeStage -Recurse -Force
$compilerStage = Join-Path $pythonStage 'bmweb'
New-Item -ItemType Directory -Path $compilerStage -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $repo 'vendor\bmweb\tools') -Destination $compilerStage -Recurse -Force
Copy-Item -LiteralPath (Join-Path $repo 'vendor\bmweb\LICENSE') -Destination (Join-Path $stage 'BMWeb-LICENSE') -Force
