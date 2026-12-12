use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use sysinfo::System;

use crate::VERSION;

pub static LAND_SYS_BASE_INFO: Lazy<LandscapeSystemInfo> = Lazy::new(LandscapeSystemInfo::new);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct XdpRedirectAbleInfo {
    pub ifname: String,
    pub redirect_able: bool,
}

/// System Basic Information
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LandscapeSystemInfo {
    /// Hostname
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub host_name: Option<String>,
    /// System Name (e.g., Linux)
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub system_name: Option<String>,
    /// Kernel Version
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub kernel_version: Option<String>,
    /// OS Version
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub os_version: Option<String>,
    /// Ostium Version
    pub landscape_version: String,
    /// CPU Architecture
    pub cpu_arch: String,
    /// System Start Time (Timestamp)
    pub start_at: u64,
}

impl Default for LandscapeSystemInfo {
    fn default() -> Self {
        Self::new()
    }
}

impl LandscapeSystemInfo {
    pub fn new() -> LandscapeSystemInfo {
        let start_at = System::boot_time();
        let cpu_arch = System::cpu_arch();
        let host_name = System::host_name();
        let system_name = System::name();
        let kernel_version = System::kernel_version();
        let os_version = System::os_version();
        let landscape_version = VERSION.to_string();

        LandscapeSystemInfo {
            start_at,
            host_name,
            system_name,
            kernel_version,
            os_version,
            landscape_version,
            cpu_arch,
        }
    }
}

/// Ostium 自己的 systemd 单元状态
///
/// 直读 `systemctl is-active` / `is-enabled`，不做缓存：面板重启后第一屏就要看到真状态，
/// 缓存的「运行中」在一次服务崩溃里会撒谎。
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LandscapeUnitState {
    /// 单元名（如 landscape.service）
    pub unit: String,
    /// `systemctl is-active` 原样输出：active / inactive / failed / unknown
    pub active: String,
    /// `systemctl is-enabled` 原样输出：enabled / disabled / static / unknown
    pub enabled: String,
}

/// CPU Usage Information
#[derive(Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CpuUsage {
    /// CPU Usage Percentage
    pub usage: f32,
    /// CPU Name
    pub name: String,
    /// Vendor ID
    pub vendor_id: String,
    /// Brand
    pub brand: String,
    /// Frequency in MHz
    pub frequency: u64,
    /// Temperature in Celsius (Optional)
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub temperature: Option<f32>,
}

impl From<&sysinfo::Cpu> for CpuUsage {
    fn from(cpu: &sysinfo::Cpu) -> Self {
        CpuUsage {
            usage: cpu.cpu_usage(),
            name: cpu.name().to_string(),
            vendor_id: cpu.vendor_id().to_string(),
            brand: cpu.brand().to_string(),
            frequency: cpu.frequency(),
            temperature: None, // Populated later via Components
        }
    }
}

/// Memory Usage Information
#[derive(Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct MemUsage {
    /// Total Memory in Bytes
    pub total_mem: u64,
    /// Used Memory in Bytes
    pub used_mem: u64,
    /// Total Swap in Bytes
    pub total_swap: u64,
    /// Used Swap in Bytes
    pub used_swap: u64,
}

/// System Load Average
#[derive(Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LoadAvg {
    /// Average load within one minute.
    pub one: f64,
    /// Average load within five minutes.
    pub five: f64,
    /// Average load within fifteen minutes.
    pub fifteen: f64,
}

impl From<sysinfo::LoadAvg> for LoadAvg {
    fn from(sysinfo::LoadAvg { one, five, fifteen }: sysinfo::LoadAvg) -> Self {
        LoadAvg { one, five, fifteen }
    }
}

/// 主机级单值历史点，给概览 CPU / 内存曲线用。
///
/// 时间戳是采样时刻的 Unix 毫秒，前端不按轮询次数推算，避免切页后
/// 用“现在”重新铺一条假曲线。
#[derive(Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct HostMetricSample {
    /// 采样时刻（Unix 毫秒）
    pub at: u64,
    /// 全局 CPU 使用率（%）
    pub cpu: f32,
    /// 内存使用率（%）
    pub mem: f32,
}

/// 后端常驻的 CPU / 内存环形历史。
///
/// `interval_ms` 与 `capacity` 一起告诉前端“一条曲线覆盖多长”，
/// 前端不再自己决定 20 点 × 3 秒这种隐式窗口。
#[derive(Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct HostMetricHistory {
    /// 采样间隔（毫秒）
    pub interval_ms: u64,
    /// 环形缓冲容量
    pub capacity: usize,
    /// 按时间递增的样本
    pub samples: Vec<HostMetricSample>,
}

impl HostMetricHistory {
    pub fn new(interval_ms: u64, capacity: usize) -> Self {
        Self {
            interval_ms,
            capacity: capacity.max(1),
            samples: Vec::new(),
        }
    }

    /// 追加一个样本并按容量截尾；同一毫秒重复采样直接覆盖最后一点。
    pub fn push(&mut self, sample: HostMetricSample) {
        if let Some(last) = self.samples.last_mut()
            && last.at == sample.at
        {
            *last = sample;
            return;
        }
        self.samples.push(sample);
        let overflow = self.samples.len().saturating_sub(self.capacity);
        if overflow > 0 {
            self.samples.drain(0..overflow);
        }
    }
}

/// Ostium Runtime Status
#[derive(Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LandscapeStatus {
    /// Global CPU Usage Percentage
    pub global_cpu_info: f32,
    /// Global/Package CPU Temperature in Celsius
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub global_cpu_temp: Option<f32>,
    /// Per-CPU Usage Information
    pub cpus: Vec<CpuUsage>,
    /// Memory Usage Information
    pub mem: MemUsage,
    /// System Uptime in Seconds
    pub uptime: u64,
    /// Load Average Information
    pub load_avg: LoadAvg,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(at: u64, cpu: f32, mem: f32) -> HostMetricSample {
        HostMetricSample { at, cpu, mem }
    }

    #[test]
    fn history_capacity_keeps_newest_samples() {
        let mut history = HostMetricHistory::new(3_000, 2);
        history.push(sample(1, 10.0, 20.0));
        history.push(sample(2, 11.0, 21.0));
        history.push(sample(3, 12.0, 22.0));

        assert_eq!(history.samples.len(), 2);
        assert_eq!(history.samples[0].at, 2);
        assert_eq!(history.samples[1].at, 3);
    }

    #[test]
    fn history_same_millisecond_overwrites_last_point() {
        let mut history = HostMetricHistory::new(3_000, 4);
        history.push(sample(1, 10.0, 20.0));
        history.push(sample(1, 40.0, 50.0));

        assert_eq!(history.samples.len(), 1);
        assert_eq!(history.samples[0].cpu, 40.0);
        assert_eq!(history.samples[0].mem, 50.0);
    }

    #[test]
    fn history_capacity_is_never_zero() {
        let history = HostMetricHistory::new(3_000, 0);
        assert_eq!(history.capacity, 1);
    }
}
