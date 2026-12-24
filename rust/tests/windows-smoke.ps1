# Verify the distribution, not a Cargo build tree. Compatible with Windows PowerShell 5.1.
param([Parameter(Mandatory=$true)][string]$Exe,[Parameter(Mandatory=$true)][string]$Data)
$ErrorActionPreference='Stop'
$Data=(Resolve-Path $Data).Path
$root=Join-Path $env:TEMP ('pdf2llm-isolated-'+[guid]::NewGuid())
$previousPath=$env:PATH
New-Item -Type Directory -Path $root | Out-Null
Copy-Item -LiteralPath $Exe -Destination (Join-Path $root 'pdf2llm.exe')
Push-Location $root
try {
    $env:PATH=''
    function Invoke-Converter {
        & .\pdf2llm.exe @args
        if ($LASTEXITCODE -ne 0) {throw "Conversion failed with $LASTEXITCODE"}
    }
    function Assert-Content([string]$File,[string]$Text) {
        $md=[IO.File]::ReadAllText((Join-Path $root $File), [Text.Encoding]::UTF8)
        if (!$md.Contains($Text)) {throw "Missing $Text in $File"}
        Write-Host "PASS $File : $Text"
    }
    Invoke-Converter --version
    if ((Get-ChildItem -File).Count -ne 1) { throw 'Unexpected runtime files' }
    $folder=[string][char]0x6587+[char]0x66F8+' 01'
    Invoke-Converter --json --jobs 2 -o $folder "$Data\sample.pdf" "$Data\vector.pdf" "$Data\architecture.drawio"
    Assert-Content "$folder\sample.md" 'Blue widget'
    Assert-Content "$folder\vector.md" 'HTTP:8080'
    Assert-Content "$folder\architecture.md" 'Amazon EC2'
    $report=Get-Content -LiteralPath "$folder\sample.json" -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($report.pages.Count -ne 2) {throw 'Invalid JSON page count'}
    Invoke-Converter -o $folder "$Data\direct-image.png" "$Data\direct-camera.JPEG" "$Data\scanned-sample.pdf"
    Assert-Content "$folder\direct-image.md" 'throughput'
    Assert-Content "$folder\direct-camera.md" 'throughput'
    Assert-Content "$folder\scanned-sample.md" 'pipeline tests'
    if (Test-Path "$Data\japanese.png") {
        Invoke-Converter -o $folder "$Data\japanese.png"
        Assert-Content "$folder\japanese.md" ([string][char]0x65e5+[char]0x672c+[char]0x8a9e)
    }
    if (Test-Path "$Data\aws-000.png") {
        Invoke-Converter --json -o $folder "$Data\aws-000.png"
        Assert-Content "$folder\aws-000.md" 'AWS Lambda'
    }
    Write-Host 'PASS single executable without PATH'
} finally {
    $env:PATH=$previousPath
    Pop-Location
    Remove-Item -LiteralPath $root -Recurse -Force
}
