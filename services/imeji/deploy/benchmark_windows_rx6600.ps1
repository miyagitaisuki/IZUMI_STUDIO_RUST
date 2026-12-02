# End-to-end Windows RX 6600 benchmark & VRAM teardown script for IMEJI v2
param(
    [string]$BaseUrl = "http://127.0.0.1:8002",
    [string]$ImageProvider = "sd_cpp_vulkan",
    [string]$SfxProvider = "dsp_synth",
    [string]$MusicProvider = "acestep_vulkan",
    [int]$HttpTimeoutSec = 210
)

$ErrorActionPreference = "Stop"

Write-Host "1) Checking /system/health ..." -ForegroundColor Cyan
Invoke-RestMethod -Uri "$BaseUrl/system/health" -Method GET -TimeoutSec 15 | ConvertTo-Json -Depth 4

Write-Host "`n2) Benchmarking 0-VRAM UI Click ($SfxProvider) ..." -ForegroundColor Cyan
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$click = Invoke-RestMethod -Uri "$BaseUrl/audio/sfx" -Method POST -TimeoutSec $HttpTimeoutSec -ContentType "application/json" -Body (@{
    prompt = "crisp wooden UI button click"
    style_preset = "ui_click"
    provider = $SfxProvider
    format = "ogg"
    wait = $true
} | ConvertTo-Json)
$sw.Stop()
Write-Host ("   UI Click latency: {0} ms | asset_id={1}" -f $sw.ElapsedMilliseconds, $click.asset_id) -ForegroundColor Green

Write-Host "`n3) Benchmarking 128x128 Image ($ImageProvider) ..." -ForegroundColor Cyan
$sw.Restart()
$img128 = Invoke-RestMethod -Uri "$BaseUrl/image/generate" -Method POST -TimeoutSec $HttpTimeoutSec -ContentType "application/json" -Body (@{
    prompt = "medieval iron sword game icon, centered"
    width = 128
    height = 128
    style_preset = "pixel_art_16bit"
    provider = $ImageProvider
    seed = 42
    wait = $true
} | ConvertTo-Json)
$sw.Stop()
Write-Host ("   128x128 Image latency: {0} ms | asset_id={1}" -f $sw.ElapsedMilliseconds, $img128.asset_id) -ForegroundColor Green

Write-Host "`n4) Benchmarking 256x256 Warm Image ($ImageProvider) ..." -ForegroundColor Cyan
$sw.Restart()
$img256 = Invoke-RestMethod -Uri "$BaseUrl/image/generate" -Method POST -TimeoutSec $HttpTimeoutSec -ContentType "application/json" -Body (@{
    prompt = "stylized fantasy treasure chest icon"
    width = 256
    height = 256
    style_preset = "ui_flat"
    provider = $ImageProvider
    seed = 43
    wait = $true
} | ConvertTo-Json)
$sw.Stop()
Write-Host ("   256x256 Warm Image latency: {0} ms | asset_id={1}" -f $sw.ElapsedMilliseconds, $img256.asset_id) -ForegroundColor Green

Write-Host "`n5) Benchmarking 10s Seamless Music Loop ($MusicProvider) ..." -ForegroundColor Cyan
$sw.Restart()
$bgm = Invoke-RestMethod -Uri "$BaseUrl/audio/music" -Method POST -TimeoutSec $HttpTimeoutSec -ContentType "application/json" -Body (@{
    prompt = "upbeat fantasy tavern background loop"
    style_preset = "bgm_fantasy"
    duration_sec = 10
    loopable = $true
    provider = $MusicProvider
    seed = 777
    wait = $true
    wait_timeout_sec = 180
} | ConvertTo-Json)
$sw.Stop()
Write-Host ("   10s Music Loop latency: {0} ms | asset_id={1}" -f $sw.ElapsedMilliseconds, $bgm.asset_id) -ForegroundColor Green

Write-Host "`n6) Triggering /system/unload to verify 0 MB VRAM idle state ..." -ForegroundColor Cyan
Invoke-RestMethod -Uri "$BaseUrl/system/unload" -Method POST -TimeoutSec 30 | ConvertTo-Json
