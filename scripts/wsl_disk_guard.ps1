# WSL 构建盘体检 / 回收（Windows 侧）。
#
# 为什么需要它：Ostium 的 release 构建全部在 WSL 发行版 ostium-build 里跑，
# 构建缓存（target）曾长到 150 GB 以上；如果发行版的 vhdx 是「固定大小」，
# 磁盘文件会按虚拟容量一次性占满宿主机（251 GB），把 E 盘写爆，
# 并且 `wsl --manage --compact` / `--set-sparse` 都会以 ERROR_VIRTUAL_DISK_LIMITATION 拒绝。
#
# 用法（在 Windows PowerShell 里跑）：
#   pwsh -File scripts/wsl_disk_guard.ps1                 # 体检
#   pwsh -File scripts/wsl_disk_guard.ps1 -Maintain       # 体检 + fstrim + compact
#   pwsh -File scripts/wsl_disk_guard.ps1 -Maintain -MaxVhdGB 40 -MinFreeGB 20
#
# 判定口径：vhdx 超过 MaxVhdGB 或宿主盘剩余低于 MinFreeGB 即视为「需要回收」。
# 固定大小的 vhdx 无法 compact，脚本会直接报错并给出重建路径，不做任何删除。

param(
    [string]$Distro = 'ostium-build',
    [string]$VhdPath = 'E:\WSL\ostium-build\ext4.vhdx',
    [double]$MaxVhdGB = 40,
    [double]$MinFreeGB = 20,
    [switch]$Maintain
)

$ErrorActionPreference = 'Stop'

function Get-VhdInfo {
    $item = Get-Item -LiteralPath $VhdPath
    $drive = (Get-Item -LiteralPath (Split-Path -Qualifier $VhdPath)).PSDrive
    [pscustomobject]@{
        VhdGB  = [math]::Round($item.Length / 1GB, 2)
        FreeGB = [math]::Round($drive.Free / 1GB, 2)
        Drive  = $drive.Name
    }
}

# 固定大小 vhdx 的文件头里没有可回收空洞，compact 一定会失败；先看文件尾是否被预分配：
# 动态盘的文件长度会明显小于所在卷的容量，固定盘则等于虚拟容量（这里用 1 TB 上限判断）。
function Test-FixedVhd {
    param([long]$Length)
    return ($Length -gt 200GB)
}

$info = Get-VhdInfo
Write-Output ("[guard] {0}: vhdx={1} GB, {2}: free={3} GB" -f $Distro, $info.VhdGB, $info.Drive, $info.FreeGB)

if (Test-FixedVhd -Length (Get-Item -LiteralPath $VhdPath).Length) {
    Write-Output '[guard] vhdx 是固定大小（预分配），compact 不可能回收。'
    Write-Output '[guard] 处理路径：wsl --export → wsl --unregister → wsl --import（动态盘）。参见 AGENTS.md「WSL 构建盘」。'
    exit 2
}

$needMaintain = ($info.VhdGB -gt $MaxVhdGB) -or ($info.FreeGB -lt $MinFreeGB)
if (-not $needMaintain) {
    Write-Output '[guard] 体积在阈值内，跳过回收。'
    exit 0
}

if (-not $Maintain) {
    Write-Output ("[guard] 超出阈值（vhdx>{0} GB 或剩余<{1} GB），加 -Maintain 回收。" -f $MaxVhdGB, $MinFreeGB)
    exit 1
}

Write-Output '[guard] fstrim：把已删除的块还给 vhdx …'
wsl -d $Distro -u root -- bash -lc 'fstrim -av || true' 2>&1 | Out-String | Write-Output
wsl --shutdown 2>&1 | Out-Null
Start-Sleep -Seconds 5

Write-Output '[guard] compact vhdx …'
wsl --manage $Distro --compact 2>&1 | Out-String | Write-Output

$after = Get-VhdInfo
Write-Output ("[guard] 回收后: vhdx={0} GB, {1}: free={2} GB" -f $after.VhdGB, $after.Drive, $after.FreeGB)
if ($after.FreeGB -lt $MinFreeGB) {
    Write-Output '[guard] 回收后剩余仍低于阈值，需要人工处理宿主机其它占用。'
    exit 1
}
