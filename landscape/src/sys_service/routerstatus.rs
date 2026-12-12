use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arc_swap::ArcSwap;
use landscape_common::concurrency::{spawn_task, task_label};
use landscape_common::sys_service::info::{
    CpuUsage, HostMetricHistory, HostMetricSample, LandscapeStatus, LoadAvg, MemUsage,
};

use sysinfo::{Components, CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

/// 后端常驻的 CPU / 内存历史；和瞬时快照同一个采样任务写入。
///
/// 3 s × 20 点 = 60 s 窗口，和概览卡片一屏能读的点数对齐。
const HOST_HISTORY_INTERVAL_MS: u64 = 3_000;
const HOST_HISTORY_CAPACITY: usize = 20;

/// Shared snapshot of the latest [`LandscapeStatus`] sample, refreshed at 1Hz
/// by the sampler task. Readers load the current value without subscribing.
///
/// 第二个返回值是 CPU / 内存环形历史。历史与快照分开拿：概览切页只读历史，
/// 不需要把整份 `LandscapeStatus` 再拉一遍。
pub fn get_sys_running_status() -> (Arc<ArcSwap<LandscapeStatus>>, Arc<Mutex<HostMetricHistory>>) {
    let status = Arc::new(ArcSwap::from_pointee(LandscapeStatus::default()));
    let history = Arc::new(Mutex::new(HostMetricHistory::new(
        HOST_HISTORY_INTERVAL_MS,
        HOST_HISTORY_CAPACITY,
    )));

    let clone_status = status.clone();
    let clone_history = history.clone();
    spawn_task(task_label::task::SYS_STATUS_SAMPLER, async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        let mut sample_seq: u64 = 0;
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        let mut components = Components::new_with_refreshed_list();

        loop {
            let mut ld_status = LandscapeStatus {
                uptime: System::uptime(),
                load_avg: LoadAvg::from(System::load_average()),
                ..LandscapeStatus::default()
            };

            sys.refresh_cpu_all();

            // Refresh temperature sensors
            // Pass `false` to only update values of existing components, avoiding expensive re-scanning of /sys/class/hwmon.
            // This ensures negligible performance impact even if called frequently (e.g. 1s).
            components.refresh(false);

            ld_status.global_cpu_info = sys.global_cpu_usage();

            // Logic to map temperatures
            // 1. Find global temperature (Package/Tdie/Tctl)
            // 2. Map per-core temperatures if possible
            let mut global_temp = None;
            let mut core_temps: Vec<(usize, f32)> = Vec::new();
            let mut temp_sum = 0.0;
            let mut temp_count = 0;

            // Prioritize specific labels for global temp
            let mut found_priority = 100;

            for component in &components {
                let label = component.label();
                if let Some(temp) = component.temperature() {
                    // Heuristic for global temp
                    let priority = if label.contains("Package id 0") {
                        1 // Intel Package
                    } else if label.contains("Tdie") {
                        2 // AMD Die
                    } else if label.contains("cpu_thermal") || label.contains("soc_thermal") {
                        3 // Generic / ARM
                    } else if label.contains("Tctl") {
                        4 // AMD Control (often offset, less preferred than Die)
                    } else {
                        100
                    };

                    if priority < found_priority {
                        global_temp = Some(temp);
                        found_priority = priority;
                    }

                    // Heuristic for core temp: "Core 0", "Core 1", etc.
                    // Note: This relies on "Core X" naming convention.
                    if label.starts_with("Core") {
                        if let Some(num_str) = label.split_whitespace().last()
                            && let Ok(core_idx) = num_str.parse::<usize>()
                        {
                            core_temps.push((core_idx, temp));
                        }
                        // Also track for average fallback
                        temp_sum += temp;
                        temp_count += 1;
                    }
                }
            }

            // Fallback: if no global package temp found, use average of cores
            if global_temp.is_none() && temp_count > 0 {
                global_temp = Some(temp_sum / temp_count as f32);
            }

            ld_status.global_cpu_temp = global_temp;

            for (i, cpu) in sys.cpus().iter().enumerate() {
                let mut cpu_usage = CpuUsage::from(cpu);

                // Try to find matching core temp
                // Note: sysinfo cpus are usually ordered.
                // Core X sensor usually maps to Physical Core X.
                // For Hyper-Threading (HT), logical CPUs often exceed the number of physical core sensors.
                // Strict mapping (Index i == Core i) is used here to ensure correctness for the first N cores.
                // Logical threads sharing a core (e.g., CPU 4 on Core 0) will NOT inherit the temperature
                // to avoid misleading data if the topology is unknown.
                if let Some((_, temp)) = core_temps.iter().find(|(idx, _)| *idx == i) {
                    cpu_usage.temperature = Some(*temp);
                }

                ld_status.cpus.push(cpu_usage);
            }

            sys.refresh_memory();
            ld_status.mem = MemUsage {
                total_mem: sys.total_memory(),
                used_mem: sys.used_memory(),
                total_swap: sys.total_swap(),
                used_swap: sys.used_swap(),
            };

            let mem_percent = if ld_status.mem.total_mem > 0 {
                ld_status.mem.used_mem as f32 / ld_status.mem.total_mem as f32 * 100.0
            } else {
                0.0
            };

            // 采样任务仍按 1 Hz 刷新瞬时快照，历史按 3 s 记一点，
            // 这样曲线窗口不变，页面也不需要自己数“第几次轮询”。
            if sample_seq.is_multiple_of(3) {
                let at = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                if let Ok(mut history) = clone_history.lock() {
                    history.push(HostMetricSample {
                        at,
                        cpu: ld_status.global_cpu_info,
                        mem: mem_percent,
                    });
                }
            }
            sample_seq = sample_seq.wrapping_add(1);

            status.store(Arc::new(ld_status));
            interval.tick().await;
        }
    });
    (clone_status, history)
}
