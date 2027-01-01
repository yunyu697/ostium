# WSL 构建盘体检 / 回收（Windows 侧）。
#
# 为什么需要它：Ostium 的 release 构建全部在 WSL 发行版 ostium-build 里跑，
# 构建缓存（target）曾长到 150 GB 以上；如果发行版的 vhdx 是「固定大小」，
# 磁盘文件会按虚拟容量一次性占满宿主机（251 GB），把 E 盘写爆，
# 并且 `wsl --manage --compact` / `--set-sparse` 都会以 ERROR_VIRTUAL_DISK_LIMITATION 拒绝。
#
# 用法（在 Windows PowerShell 里跑）：
#   pwsh -File scripts/wsl_disk_guard.ps1                 # 体检
#   pwsh -File scripts/wsl_disk_guard.ps1 -Maintain       # 体检 + fstrim + diskpart compact
#   pwsh -File scripts/wsl_disk_guard.ps1 -Maintain -MaxVhdGB 40 -MinFreeGB 20
#
# 判定口径：vhdx 超过 MaxVhdGB 或宿主盘剩余低于 MinFreeGB 即视为「需要回收」。
# 固定大小的 vhdx 无法 compact，脚本会直接报错并给出重建路径，不做任何删除。

param(
    [string]$Distro = 'ostium-build',
    [string]$VhdPath = 'E:\WSL\ostium-build\ext4.vhdx',
    [double]$MaxVhdGB = 65,
    [double]$MaxIncrementalGB = 2,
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

# 固定大小 vhdx 的文件头里没有可回收空洞，compact 一定会失败；先看文件尾是否被预分配：# 动态盘的文件长度会明显小于所在卷的容量，固定盘则等于虚拟容量（这里用 1 TB 上限判断）。
function Test-FixedVhd {
    param([long]$Length)
    return ($Length -gt 200GB)
}

# 在发行版里执行一段 bash：先落成临时 .sh 再 `bash <脚本>`，不要用 `bash -lc '…'` 传复合命令。
# 教训（2026-12-25）：`bash -lc 'd=~/...; echo "$d"'` 经 PowerShell 传进 WSL 后赋值丢失，
# `$d` 恒为空、`[ -d "$d" ]` 恒假，于是增量缓存读数永远 0 —— 唯一的预防判据被静默废掉，
# `target/debug/incremental` 一路长到 23 GB，而 guard 每次都报「0 GB，无需回收」。
function Invoke-InDistro {
    param([string]$Command, [string]$Distro)
    $sh = Join-Path $env:TEMP ('wsl-guard-' + [guid]::NewGuid().ToString('N').Substring(0, 8) + '.sh')
    Set-Content -LiteralPath $sh -Value ($Command -replace "`r`n", "`n") -Encoding utf8 -NoNewline
    $win = (Get-Item -LiteralPath $sh).FullName
    $wslPath = '/mnt/' + $win.Substring(0, 1).ToLower() + ($win.Substring(2) -replace '\\', '/')
    try { return (& wsl.exe -d $Distro -- bash $wslPath 2>$null) } finally { [IO.File]::Delete($sh) }
}


# 用 diskpart 的 attach vdisk readonly → compact vdisk → detach vdisk 回收；
# `wsl --manage --compact` 在部分 WSL 版本是空操作（实测 44.05 GB 一字节没变），不再作为回收路径。
function Invoke-DiskPartCompact {
    param([string]$Path)
    $dp = Join-Path $env:TEMP ('wsl-guard-' + [guid]::NewGuid().ToString('N').Substring(0, 8) + '.txt')
    $lines = @(
        "select vdisk file=`"$Path`""
        "attach vdisk readonly"
        "compact vdisk"
        "detach vdisk"
    )
    Set-Content -LiteralPath $dp -Value $lines -Encoding ascii
    try {
        $out = & diskpart.exe /s $dp 2>&1 | Out-String
        $code = $LASTEXITCODE
    } finally {
        if (Test-Path -LiteralPath $dp) { [IO.File]::Delete($dp) }
    }
    Write-Output $out
    if ($code -ne 0) {
        # compact 失败时可能仍处于 readonly attach；单独再尝试 detach，不把盘留在挂载态。
        $detach = Join-Path $env:TEMP ('wsl-guard-' + [guid]::NewGuid().ToString('N').Substring(0, 8) + '.txt')
        Set-Content -LiteralPath $detach -Value @(
            "select vdisk file=`"$Path`""
            "detach vdisk"
        ) -Encoding ascii
        try { & diskpart.exe /s $detach 2>&1 | Out-Null } finally {
            if (Test-Path -LiteralPath $detach) { [IO.File]::Delete($detach) }
        }
        throw ("diskpart compact 失败（exit={0}）；若报占用先 wsl --shutdown，仍冲突则提权重启 vds 服务后重试 detach vdisk。" -f $code)
    }
}

$info = Get-VhdInfo
Write-Output ("[guard] {0}: vhdx={1} GB, {2}: free={3} GB" -f $Distro, $info.VhdGB, $info.Drive, $info.FreeGB)

if (Test-FixedVhd -Length (Get-Item -LiteralPath $VhdPath).Length) {
    Write-Output '[guard] vhdx 是固定大小（预分配），compact 不可能回收。'
    Write-Output '[guard] 处理路径：wsl --export → wsl --unregister → wsl --import（动态盘）。参见 AGENTS.md「WSL 构建盘」。'
    exit 2
}

# 两个判据各管一件事：
#   - vhdx 阈值管「已经撑大了」：回收增量缓存 + fstrim + compact 之后的地板实测 50 GB
#     （target ~37 GB：deps 27 / x86_64-unknown-linux-gnu 8 / release 2，系统 ~10 GB），
#     所以阈值定 65 GB —— 比地板高 15 GB 才报，避免「常态就红」把门禁叫成噪声；
#   - 增量缓存阈值管「正在长」：`target/debug/incremental` 超过 2 GB 就清，不必等 vhdx 变大（它曾长到 67 GB，2026-12-25 又长到 23 GB）。
$incNow = 0
$incRaw = Invoke-InDistro -Distro $Distro -Command 'du -sm "$HOME/landscape-build/target/debug/incremental" 2>/dev/null | cut -f1' | Select-Object -Last 1
if ($incRaw) { $incNow = [double]$incRaw }
$incGB = [math]::Round($incNow / 1024, 2)
Write-Output ("[guard] 增量缓存 target/debug/incremental = {0} GB" -f $incGB)

$needMaintain = ($info.VhdGB -gt $MaxVhdGB) -or ($info.FreeGB -lt $MinFreeGB) -or ($incGB -gt $MaxIncrementalGB)
if (-not $needMaintain) {
    Write-Output '[guard] 体积在阈值内，跳过回收。'
    exit 0
}

if (-not $Maintain) {
    Write-Output ("[guard] 超出阈值（vhdx>{0} GB / 增量缓存>{1} GB / 剩余<{2} GB），加 -Maintain 回收。" -f $MaxVhdGB, $MaxIncrementalGB, $MinFreeGB)
    exit 1
}

# 先删增量缓存再 compact：`target/debug/incremental` 是体积真凶（2026-12-21 单目录 67 GB），
# 只 compact 不删它，下次跑门禁立刻重新长回来。
Write-Output '[guard] 清理增量编译缓存 target/debug/incremental …'
$incMB = Invoke-InDistro -Distro $Distro -Command @'
d="$HOME/landscape-build/target/debug/incremental"
if [ -d "$d" ]; then du -sm "$d" | cut -f1; rm -rf "$d"; else echo 0; fi
'@ | Select-Object -Last 1
Write-Output ("[guard] 增量缓存已清：{0} MB" -f "$incMB")

Write-Output '[guard] fstrim：把已删除的块还给 vhdx …'
wsl -d $Distro -u root -- bash -lc 'fstrim -av || true' 2>&1 | Out-String | Write-Output
wsl --shutdown 2>&1 | Out-Null
Start-Sleep -Seconds 5

Write-Output '[guard] compact vhdx（diskpart attach readonly → compact → detach）…'
$pre = Get-VhdInfo
Invoke-DiskPartCompact -Path $VhdPath

$after = Get-VhdInfo
Write-Output ("[guard] 回收后: vhdx={0} GB, {1}: free={2} GB" -f $after.VhdGB, $after.Drive, $after.FreeGB)

# `wsl --manage --compact` 在部分 WSL 版本上是空操作（实测 44.05 GB 一个字节没变），
# 别把「命令没报错」当成「回收成功」。
if (($pre.VhdGB - $after.VhdGB) -lt 0.5 -and $after.VhdGB -ge $MaxVhdGB) {
    Write-Output '[guard] diskpart compact 未生效（vhdx 体积几乎没变）。'
    Write-Output '[guard] 若 compact 报占用：先 wsl --shutdown；仍冲突则提权重启 vds 服务后重试 diskpart detach vdisk。'
    exit 1
}
if ($after.FreeGB -lt $MinFreeGB) {
    Write-Output '[guard] 回收后剩余仍低于阈值，需要人工处理宿主机其它占用。'
    exit 1
}
