# download_npu_models.ps1
# Downloads AMD NPU-optimized Whisper small model for Ryzen AI
# These are INT8 quantized ONNX models specifically compiled for XDNA NPU

param(
    [string]$ModelSize = "small"
)

$modelBase = Join-Path $env:USERPROFILE ".sound-to-text-real-time\models"
$modelDir = Join-Path $modelBase $ModelSize
$null = New-Item -ItemType Directory -Force -Path $modelDir

Write-Host "Downloading AMD NPU-optimized Whisper $ModelSize model..." -ForegroundColor Cyan
Write-Host "Target directory: $modelDir" -ForegroundColor Gray

# AMD provides NPU-optimized Whisper models on HuggingFace
# These are pre-quantized INT8 ONNX models for XDNA NPU
$hfBase = "https://huggingface.co/amd/whisper-$ModelSize-onnx-npu/resolve/main"

$files = @(
    "encoder_model.onnx",
    "decoder_model.onnx", 
    "tokenizer.json",
    "vocabulary.json",
    "config.json"
)

$downloaded = 0
foreach ($file in $files) {
    $dest = Join-Path $modelDir $file
    if (Test-Path $dest) {
        Write-Host "[SKIP] $file already exists" -ForegroundColor Yellow
        $downloaded++
        continue
    }
    
    $url = "$hfBase/$file"
    Write-Host "[DOWN] $file ..." -ForegroundColor White -NoNewline
    
    try {
        Invoke-WebRequest -Uri $url -OutFile $dest -UseBasicParsing -ErrorAction Stop
        $size = [math]::Round((Get-Item $dest).Length / 1MB, 1)
        Write-Host " OK ($size MB)" -ForegroundColor Green
        $downloaded++
    } catch {
        Write-Host " FAILED: $_" -ForegroundColor Red
    }
}

if ($downloaded -eq $files.Count) {
    Write-Host "`nAll NPU model files downloaded successfully!" -ForegroundColor Green
    Write-Host "Model ready at: $modelDir" -ForegroundColor Cyan
} else {
    Write-Host "`nWARNING: Some files failed to download." -ForegroundColor Yellow
    Write-Host "The AMD NPU-optimized model requires amd/whisper-$ModelSize-onnx-npu on HuggingFace." -ForegroundColor Gray
    Write-Host "If the download failed, you may need to use the standard FP32 model with GPU instead." -ForegroundColor Gray
}
