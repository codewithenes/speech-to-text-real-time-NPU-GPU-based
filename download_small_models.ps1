# PowerShell Script to download Silero VAD and Whisper Small ONNX models

# Force TLS 1.2 / TLS 1.3 for secure downloads
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 -bor [Net.SecurityProtocolType]::Tls13

$BaseDir = "$env:USERPROFILE\.sound-to-text-real-time"
$ModelsDir = Join-Path $BaseDir "models"
$SmallModelDir = Join-Path $ModelsDir "small"

# Create directories
New-Item -ItemType Directory -Force -Path $SmallModelDir | Out-Null

Write-Host "--------------------------------------------------------" -ForegroundColor Cyan
Write-Host "Ryzen Sound-to-Text Model Downloader (Whisper Small)" -ForegroundColor Cyan
Write-Host "Target: $SmallModelDir" -ForegroundColor Cyan
Write-Host "--------------------------------------------------------" -ForegroundColor Cyan

# Helper function to download file safely using curl.exe
function Invoke-SafeDownload {
    param(
        [string]$Uri,
        [string]$OutFile,
        [string]$FriendlyName,
        [long]$MinSize
    )
    
    if (Test-Path $OutFile) {
        $item = Get-Item $OutFile
        if ($item.Length -ge $MinSize) {
            Write-Host "$FriendlyName already exists and is valid ($($item.Length) bytes)." -ForegroundColor Gray
            return
        }
        Write-Host "$FriendlyName is incomplete ($($item.Length) bytes, expected >= $MinSize). Redownloading..." -ForegroundColor Yellow
        Remove-Item $OutFile -Force
    }

    Write-Host "Downloading $FriendlyName..." -ForegroundColor Yellow
    try {
        & curl.exe -L -o $OutFile $Uri
        if (Test-Path $OutFile) {
            $item = Get-Item $OutFile
            if ($item.Length -ge $MinSize) {
                Write-Host "Successfully downloaded $FriendlyName." -ForegroundColor Green
            } else {
                throw "Downloaded file size ($($item.Length) bytes) is less than expected minimum ($MinSize bytes)."
            }
        } else {
            throw "File was not saved."
        }
    } catch {
        Write-Error "Failed to download $FriendlyName. Error: $_"
    }
}

# 1. Download Whisper Vocab JSON
Invoke-SafeDownload -Uri "https://huggingface.co/onnx-community/whisper-small/resolve/main/vocab.json" -OutFile (Join-Path $SmallModelDir "vocab.json") -FriendlyName "Whisper Vocab (vocab.json)" -MinSize 900000

# 2. Download Whisper Encoder ONNX (~150MB)
Invoke-SafeDownload -Uri "https://huggingface.co/onnx-community/whisper-small/resolve/main/onnx/encoder_model.onnx" -OutFile (Join-Path $SmallModelDir "encoder_model.onnx") -FriendlyName "Whisper Encoder (encoder_model.onnx)" -MinSize 140000000

# 3. Download Whisper Decoder ONNX (~460MB)
Invoke-SafeDownload -Uri "https://huggingface.co/onnx-community/whisper-small/resolve/main/onnx/decoder_model.onnx" -OutFile (Join-Path $SmallModelDir "decoder_model.onnx") -FriendlyName "Whisper Decoder (decoder_model.onnx)" -MinSize 440000000

Write-Host "--------------------------------------------------------" -ForegroundColor Cyan
Write-Host "Verification:" -ForegroundColor Cyan
$AllOK = $true
foreach ($file in @(
    (Join-Path $SmallModelDir "vocab.json"),
    (Join-Path $SmallModelDir "encoder_model.onnx"),
    (Join-Path $SmallModelDir "decoder_model.onnx")
)) {
    if (Test-Path $file) {
        $size = (Get-Item $file).Length
        if ($size -gt 1000) {
            Write-Host "[OK] $(Split-Path $file -Leaf) ($($size) bytes)" -ForegroundColor Green
        } else {
            Write-Host "[FAIL] $(Split-Path $file -Leaf) is corrupted (too small)" -ForegroundColor Red
            $AllOK = $false
        }
    } else {
        Write-Host "[FAIL] $(Split-Path $file -Leaf) is missing" -ForegroundColor Red
        $AllOK = $false
    }
}

if ($AllOK) {
    Write-Host "All models verified and ready!" -ForegroundColor Green
} else {
    Write-Host "Some models failed. Please run the script again." -ForegroundColor Red
}
Write-Host "--------------------------------------------------------" -ForegroundColor Cyan
