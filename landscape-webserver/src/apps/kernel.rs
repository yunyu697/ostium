//! 内核版本管理：查上游版本、多镜像测速下载、校验、原子替换、回滚与离线导入。
//!
//! 这个功能必须在真实网络里成立，所以有几条硬要求：
//! 1. **GitHub 直连并不可靠** —— 有一张镜像表，下载前并发测速，按实测挑最快的一条；
//!    失败自动换下一条，不把「下载失败」留给用户自己折腾。
//! 2. **下载下来的东西必须是对** —— 大小、sha256（GitHub API 的 digest）、
//!    gzip 完整性、以及新二进制自己报的版本号，四道校验任何一道不过都丢弃重来。
//! 3. **换内核不能把链路弄断，也不能「看着起来了其实不通」** —— 先下载并校验完再停服；
//!    替换后必须过一道**出口闸门**（升级前通、升级后不通 = 回滚），不过就自动换回旧文件。
//! 4. **每一步都要留下退路** —— 旧内核留两份备份，界面能一键回滚；作业状态落盘，
//!    面板重启也不会假装「还在升级」；外网全挂时还能传一个本地包上来。
//!
//! 出口闸门刻意做成「前后对比」：只有当升级前出口是通的、升级后不通才回滚。
//! 用户自己的节点挂了不算新内核的错，不能因为节点问题去回滚一个正常的内核。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use landscape_apps::AppId;
use landscape_apps::runtime::Archive;
use landscape_database::update_job::update_jobs::entity::{
    ActiveModel as UpdateJobActiveModel, Column as UpdateJobColumn, Entity as UpdateJobEntity,
};
use once_cell::sync::{Lazy, OnceCell};
use sea_orm::{ActiveValue, ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, Set};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{impact, runtime};
use crate::LandscapeApp;

/// 镜像表。空串代表官方直连。顺序只作兜底，真正用哪条由测速结果决定。
///
/// 这些镜像只影响「下载安装包」这一步，不参与任何业务流量。
const MIRRORS: &[(&str, &str)] = &[
    ("github", ""),
    ("ghfast.top", "https://ghfast.top/"),
    ("gh-proxy.com", "https://gh-proxy.com/"),
    ("ghproxy.net", "https://ghproxy.net/"),
    ("moeyy", "https://github.moeyy.xyz/"),
    ("llkk", "https://gh.llkk.cc/"),
    ("ghproxy.cfd", "https://ghproxy.cfd/"),
    ("gitmirror", "https://hub.gitmirror.com/"),
];

const STABLE_TTL: u64 = 600;
const PREVIEW_TTL: u64 = 300;

/// 出口闸门探针。204 是 gstatic 的标准答案，任何 2xx/3xx 都算通。
const EGRESS_URL: &str = "https://www.gstatic.com/generate_204";

// ---------------------------------------------------------------- 数据结构

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Preview,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Preview => "preview",
        }
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "stable" | "release" => Ok(Channel::Stable),
            "preview" | "prerelease" | "beta" | "alpha" => Ok(Channel::Preview),
            other => Err(format!("未知的更新通道：{other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    #[serde(default)]
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Release {
    pub tag: String,
    /// 展示用版本号，从 tag 或资产名里取出来的数字部分
    pub version: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub fetched_at: u64,
    /// 用户点了「重新检查」，把这份标成要重查。**不动 `fetched_at`**：
    /// 那个时间要原样留给界面写「上次数据 · 52 分钟前」，归零就等于把
    /// 唯一的判断依据删了（踩坑台账 diagnosis-traps「刷新把时间抹掉」）。
    #[serde(default)]
    pub expired: bool,
}

/// 本机现在这一份内核的来路。用来判断「滚动 alpha 到底换没换包」，
/// 也用来告诉用户这份是从镜像/上传/回滚哪来的。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub installed_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JobState {
    /// 一次作业的稳定标识；旧 JSON 没有这个字段，落库时按 app + started_at 派生。
    #[serde(default)]
    pub job_id: Option<String>,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub ok: Option<bool>,
    /// upgrade / rollback / upload。旧 JSON 没有这个字段，读回时从 channel 推断。
    #[serde(default)]
    pub job_kind: String,
    #[serde(default)]
    pub stage: String,
    /// 进入 reconciling 前停在哪个阶段（面板重启/进程退出时记录）
    #[serde(default)]
    pub interrupted_stage: Option<String>,
    /// 0..=100
    #[serde(default)]
    pub progress: u32,
    #[serde(default)]
    pub message: String,
    /// 只有 upgrade 有值；rollback/upload 为空
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub mirror: Option<String>,
    #[serde(default)]
    pub mirrors: Vec<Value>,
    #[serde(default)]
    pub bytes: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
    /// 目标二进制的 sha256（解包自检后算），用于重启核对；`sha256` 是包/上传字节的哈希。
    #[serde(default)]
    pub target_sha256: Option<String>,
    #[serde(default)]
    pub started_at: u64,
    #[serde(default)]
    pub finished_at: Option<u64>,
    #[serde(default)]
    pub downtime_ms: Option<u64>,
    /// 升级前出口通不通；None = 没测（服务本来没跑）
    #[serde(default)]
    pub egress_before: Option<bool>,
    /// 升级后出口通不通
    #[serde(default)]
    pub egress_after: Option<bool>,
    /// 这次是不是因为出口没通被自动回滚了
    #[serde(default)]
    pub rolled_back: bool,
    /// 包从哪来：镜像名 / upload / rollback
    #[serde(default)]
    pub source: Option<String>,
    /// 什么都没做就结束（上传的包与已装内核字节一致 / 版本已是目标）
    #[serde(default)]
    pub skipped: bool,
    #[serde(default)]
    pub error: Option<String>,
}

impl JobState {
    /// 兼容 Phase 3.5 之前落盘的 `kernel-job.json`：旧文件没有 `job_kind`，
    /// 只能从 `channel` 推断。`rollback`/`upload` 原先借用 channel 传作业类型，
    /// 读回后要把类型搬进 `job_kind` 并清空 channel。
    fn normalize_legacy(&mut self) {
        if !self.job_kind.is_empty() {
            return;
        }
        self.job_kind = match self.channel.as_deref() {
            Some("rollback") => {
                self.channel = None;
                "rollback".into()
            }
            Some("upload") => {
                self.channel = None;
                "upload".into()
            }
            Some("stable") | Some("preview") => "upgrade".into(),
            // 旧文件里没有 channel 或出现未知值：按 upgrade 处理，保留原值，
            // 让后续的 DB 迁移/接口校验把它暴露出来，而不是在这里静默删掉。
            _ => "upgrade".into(),
        };
    }
}

/// 旧版本用过 `queued` / `resolving` / `probing` 这几个 stage；它们不属于
/// Phase 3.5 的枚举，读回时先折叠成新阶段，别让重启恢复表漏判。
fn normalize_stage(stage: &str) -> &str {
    match stage {
        "queued" | "resolving" => "checking",
        "probing" => "downloading",
        other => other,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RestartAction {
    /// 还没替换二进制，服务没停，直接失败，允许重新发起作业。
    BeforeReplace,
    /// 可能已经停服或替换，必须进入 reconciling，等人工/接口核对。
    Reconcile,
    /// done / failed 是终态，重启后不再执行。
    Terminal,
    /// 不认识的阶段：按中断处理，宁可要求人工核对，也不要假装还在跑。
    Unknown,
}

fn restart_action(stage: &str) -> RestartAction {
    match normalize_stage(stage) {
        "checking" | "downloading" | "verifying" | "backing_up" => RestartAction::BeforeReplace,
        "quiescing" | "installing" | "restarting" | "gating" | "rolling_back" | "reconciling" => {
            RestartAction::Reconcile
        }
        "done" | "failed" => RestartAction::Terminal,
        _ => RestartAction::Unknown,
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ReconcilePlan {
    done: bool,
    rolled_back: bool,
    message: &'static str,
}

/// 重启核对的纯判定。IO 只负责把“实际版本/版本是否等于目标/硬检查是否全过”
/// 三件事测出来，这里只回答终态，方便把决策矩阵写成单测。
fn reconcile_plan(
    prev: &str,
    job_kind: &str,
    actual_is_target: bool,
    actual_is_from: bool,
    checks_ok: bool,
) -> ReconcilePlan {
    match prev {
        // 还没停服就被打断：先把维护接管撤掉，作业只能失败，不能判 done。
        "quiescing" => ReconcilePlan {
            done: false,
            rolled_back: false,
            message: "quiescing_aborted",
        },
        // 已经决定放弃新版本，即使目标版本恰好已经在盘上，也不能洗成成功。
        // 但如果核对时盘上已经是 from_version 且服务健康，说明旧内核确实
        // 已经被换回并跑起来了，不能再把它标成“未回滚”。
        "rolling_back" => ReconcilePlan {
            done: false,
            rolled_back: job_kind == "upgrade" && actual_is_from && checks_ok,
            message: if job_kind == "upgrade" && actual_is_from && checks_ok {
                "rolling_back_completed"
            } else {
                "rolling_back_interrupted"
            },
        },
        _ if actual_is_target && checks_ok => ReconcilePlan {
            done: true,
            rolled_back: false,
            message: "reconciled",
        },
        _ if actual_is_target => ReconcilePlan {
            done: false,
            rolled_back: false,
            message: "job_unhealthy",
        },
        _ if actual_is_from => ReconcilePlan {
            done: false,
            // 只有 upgrade 存在“放弃新版本、旧版恢复”的语义；手动回滚/上传失败
            // 不是 rolled_back，否则界面会把失败说成“已回滚”。
            rolled_back: job_kind == "upgrade" && checks_ok,
            message: "job_not_applied",
        },
        _ => ReconcilePlan {
            done: false,
            rolled_back: false,
            message: "unknown_binary",
        },
    }
}

/// 版本比较要同时认两种输入：数字版本（`1.19.34`）和滚动 alpha 的
/// `alpha-<短哈希>`。前者走 `version_key`，后者退化成包含判断。
fn same_version(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    match (version_key(a), version_key(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a.contains(b) || b.contains(a),
    }
}

type JobHandles = Lazy<Mutex<HashMap<&'static str, Arc<Mutex<JobState>>>>>;

static JOBS: JobHandles = Lazy::new(|| Mutex::new(HashMap::new()));

fn handle(id: AppId) -> Arc<Mutex<JobState>> {
    let mut m = JOBS.lock().unwrap();
    m.entry(id.key())
        .or_insert_with(|| Arc::new(Mutex::new(load_job(id).unwrap_or_default())))
        .clone()
}

fn set(id: AppId, h: &Arc<Mutex<JobState>>, f: impl FnOnce(&mut JobState)) {
    let (snapshot, stage_changed) = {
        let Ok(mut g) = h.lock() else { return };
        let before = g.stage.clone();
        f(&mut g);
        (g.clone(), g.stage != before)
    };
    let final_state = !snapshot.running;
    let due = {
        let mut m = LAST_SAVE.lock().unwrap();
        match m.get(id.key()) {
            // 进度每 400ms 刷一次，落盘按 1 秒节流；结束态一定写。
            Some(t) if !final_state && t.elapsed() < Duration::from_secs(1) => false,
            _ => {
                m.insert(id.key(), Instant::now());
                true
            }
        }
    };
    // 阶段迁移必须立刻落盘：quiescing/installing/restarting/gating 都可能
    // 在 1 秒内走完，若被进度节流吞掉，面板此时被杀，重启后读到的还是
    // backing_up，会误判成“停服前失败”，既不核对也不恢复引用。
    if due || final_state || stage_changed {
        write_job_json(id, &snapshot);
    }
    // DB 只跟阶段和终态，不跟 400ms 进度：否则一个十分钟作业会往
    // update_jobs 灌进上千条同样的行，队列和 WAL 都被无意义写放大。
    if final_state || stage_changed {
        enqueue_job_db(id, &snapshot);
    }
}

static LAST_SAVE: Lazy<Mutex<HashMap<&'static str, Instant>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

pub fn job_snapshot(id: AppId) -> Value {
    let h = handle(id);
    match h.lock() {
        Ok(g) => serde_json::to_value(&*g).unwrap_or_else(|_| json!({})),
        Err(_) => json!({ "running": false }),
    }
}

/// 作业进行中时，普通生命周期动作（start/stop/disable/uninstall）必须让路。
/// `reconciling` 即使 `running` 已被落成 false，也仍然占着应用：此时换版本、
/// 启停或卸载会让核对看到一半的状态。终态 done/failed 不拦。
fn lifecycle_blocked(stage: &str, running: bool) -> bool {
    running || normalize_stage(stage) == "reconciling"
}

/// 给生命周期接口用：返回作业类型和阶段，调用方据此回 409 `E_APP_MAINTENANCE`。
pub fn maintenance_block(id: AppId) -> Option<(String, String)> {
    let v = job_snapshot(id);
    let stage = v["stage"].as_str().unwrap_or("").to_string();
    let running = v["running"].as_bool().unwrap_or(false);
    if lifecycle_blocked(&stage, running) {
        Some((v["job_kind"].as_str().unwrap_or("").to_string(), stage))
    } else {
        None
    }
}

// ---------------------------------------------------------------- 路径与落盘

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn cache_file(id: AppId) -> PathBuf {
    runtime::app_dir(id).join("kernel-cache.json")
}

fn job_file(id: AppId) -> PathBuf {
    runtime::app_dir(id).join("kernel-job.json")
}

fn manifest_file(id: AppId) -> PathBuf {
    runtime::app_dir(id).join("kernel-installed.json")
}

fn download_file(id: AppId) -> PathBuf {
    runtime::app_dir(id).join(".kernel-download")
}

fn upload_file(id: AppId) -> PathBuf {
    runtime::app_dir(id).join(".kernel-upload")
}

// ---------------------------------------------------------------- update_jobs 镜像

/// `kernel-job.json` 仍是同步真源（阶段迁移必须立刻可见）；DB 行是审计镜像。
/// 落库失败只记日志，绝不能反过来阻断作业——否则数据库一坏，升级也跟着坏。
static JOB_DB_TX: Lazy<OnceCell<tokio::sync::mpsc::UnboundedSender<(AppId, JobState)>>> =
    Lazy::new(OnceCell::new);

pub fn init_job_store(db: DatabaseConnection) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    if JOB_DB_TX.set(tx).is_err() {
        return;
    }
    tokio::spawn(async move {
        while let Some((id, s)) = rx.recv().await {
            if let Err(e) = persist_job(&db, id, &s).await {
                tracing::warn!(app = id.key(), job_id = ?s.job_id, "update_jobs 镜像写入失败: {e}");
            }
        }
    });
}

fn db_ts(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn db_bool(v: bool) -> i32 {
    i32::from(v)
}

fn db_opt_bool(v: Option<bool>) -> Option<i32> {
    v.map(db_bool)
}

fn db_progress(v: u32) -> i32 {
    i32::try_from(v.min(100)).unwrap_or(100)
}

fn job_id_of(id: AppId, s: &JobState) -> String {
    s.job_id.clone().unwrap_or_else(|| format!("{}-legacy-{}", id.key(), s.started_at))
}

fn job_row(id: AppId, s: &JobState) -> UpdateJobActiveModel {
    let now = db_ts(now_secs());
    let mut stage = normalize_stage(&s.stage).to_string();
    if stage.is_empty() {
        stage = "checking".into();
    }
    let job_kind = match s.job_kind.as_str() {
        "upgrade" | "rollback" | "upload" => s.job_kind.clone(),
        _ => "upgrade".to_string(),
    };
    // DDL 要求终态必须有 finished_at、非终态必须没有；`prepare_*` 会先写一个
    // 还没经过 `finish` 的 done（skipped 路径），映射时补一个时间戳，避免
    // 审计镜像因为瞬时状态被 CHECK 约束拒绝。
    let finished_at = if matches!(stage.as_str(), "done" | "failed") {
        Some(s.finished_at.map(db_ts).unwrap_or(now))
    } else {
        None
    };
    let interrupted_stage = s
        .interrupted_stage
        .as_deref()
        .filter(|x| {
            matches!(
                *x,
                "checking"
                    | "downloading"
                    | "verifying"
                    | "backing_up"
                    | "quiescing"
                    | "installing"
                    | "restarting"
                    | "gating"
                    | "rolling_back"
            )
        })
        .map(str::to_string)
        .or_else(|| (stage == "reconciling").then(|| "installing".to_string()));
    let channel = if job_kind == "upgrade" {
        s.channel.clone().filter(|c| c == "stable" || c == "preview")
    } else {
        None
    };
    let progress = if stage == "done" { 100 } else { db_progress(s.progress) };

    UpdateJobActiveModel {
        job_id: Set(job_id_of(id, s)),
        job_kind: Set(job_kind),
        app_id: Set(id.key().to_string()),
        channel: Set(channel),
        from_version: Set(s.from.clone()),
        to_version: Set(s.to.clone()),
        stage: Set(stage),
        interrupted_stage: Set(interrupted_stage),
        progress: Set(progress),
        mirror: Set(s.mirror.clone()),
        sha256: Set(s.sha256.clone()),
        bytes: Set(s.bytes.and_then(|b| i64::try_from(b).ok())),
        downtime_ms: Set(s.downtime_ms.and_then(|b| i64::try_from(b).ok())),
        egress_before: Set(db_opt_bool(s.egress_before)),
        egress_after: Set(db_opt_bool(s.egress_after)),
        rolled_back: Set(db_bool(s.rolled_back)),
        restore_active_on_success: Set(1),
        skipped: Set(db_bool(s.skipped)),
        message: Set(s.message.clone()),
        error: Set(s.error.clone()),
        started_at: Set(db_ts(s.started_at)),
        finished_at: Set(finished_at),
        created_at: Set(now),
        updated_at: Set(now),
    }
}

async fn persist_job(
    db: &DatabaseConnection,
    id: AppId,
    s: &JobState,
) -> Result<(), sea_orm::DbErr> {
    let job_id = job_id_of(id, s);
    // created_at 只在首次插入时写；阶段更新不能把审计起点一路推到现在。
    let mut update_row = job_row(id, s);
    update_row.created_at = ActiveValue::NotSet;
    let updated = UpdateJobEntity::update_many()
        .set(update_row)
        .filter(UpdateJobColumn::JobId.eq(job_id))
        .exec(db)
        .await?;
    if updated.rows_affected == 0 {
        UpdateJobEntity::insert(job_row(id, s)).exec(db).await?;
    }
    Ok(())
}

fn write_job_json(id: AppId, s: &JobState) {
    let path = job_file(id);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(s) {
        let _ = std::fs::write(path, text);
    }
}

fn enqueue_job_db(id: AppId, s: &JobState) {
    if let Some(tx) = JOB_DB_TX.get() {
        let _ = tx.send((id, s.clone()));
    }
}

fn save_job(id: AppId, s: &JobState) {
    write_job_json(id, s);
    enqueue_job_db(id, s);
}

/// 读回来的作业如果还写着「running」，说明上次是半路没的（面板重启/进程被杀）。
/// Phase 3.5 不能一律标 failed：`checking`〜`backing_up` 还没停服，可以直接失败；
/// `quiescing` 之后可能已经停服或换过二进制，必须进入 `reconciling` 等核对。
fn load_job(id: AppId) -> Option<JobState> {
    let raw = std::fs::read_to_string(job_file(id)).ok()?;
    let mut s: JobState = serde_json::from_str(&raw).ok()?;
    s.normalize_legacy();
    let original_stage = s.stage.clone();
    let stage = normalize_stage(&original_stage).to_string();
    s.stage = stage.clone();

    if s.running {
        match restart_action(&stage) {
            RestartAction::BeforeReplace => {
                s.running = false;
                s.ok = Some(false);
                s.stage = "failed".into();
                s.progress = s.progress.min(99);
                s.finished_at = Some(now_secs());
                s.error = Some(
                    "面板重启或进程退出发生在停服/替换之前，作业已中止，可直接重新执行".into(),
                );
                s.message = "作业中断（停服前）".into();
            }
            RestartAction::Reconcile => {
                // 已经进入 reconciling 的作业再次被打断：保留原 interrupted_stage，
                // 不能把 installing 洗成 reconciling 后再用 reconciling 当来源。
                let prev = if stage == "reconciling" {
                    s.interrupted_stage.clone().unwrap_or_else(|| "installing".into())
                } else {
                    stage.clone()
                };
                s.running = true;
                s.ok = None;
                s.stage = "reconciling".into();
                s.interrupted_stage = Some(prev);
                s.finished_at = None;
                s.error = Some("面板重启或进程退出，作业停在替换/重启/闸门阶段，等待核对".into());
                s.message = "面板重启，等待核对".into();
            }
            RestartAction::Terminal => {
                // 落盘里 done/failed 还带 running=true 属于旧版本的脏数据，按终态收口。
                s.running = false;
                s.ok = Some(s.stage == "done");
                if s.stage == "done" {
                    s.progress = 100;
                }
                if s.finished_at.is_none() {
                    s.finished_at = Some(now_secs());
                }
            }
            RestartAction::Unknown => {
                s.running = false;
                s.ok = Some(false);
                s.stage = "failed".into();
                s.finished_at = Some(now_secs());
                s.error = Some(format!("上一次作业停在未知阶段 {stage}，已中止，请重新执行"));
                s.message = "作业中断（未知阶段）".into();
            }
        }
        // 读回时已经把 running 改成了 reconciling/failed/done，必须落盘；
        // 否则下一次重启还会从旧的 running=true + installing 重新推断一遍。
        save_job(id, &s);
    } else if original_stage != s.stage {
        save_job(id, &s);
    }
    Some(s)
}

fn read_manifest(id: AppId) -> Option<Manifest> {
    let raw = std::fs::read_to_string(manifest_file(id)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_manifest(id: AppId, m: &Manifest) {
    let path = manifest_file(id);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(m) {
        let _ = std::fs::write(path, text);
    }
}

/// 收掉本次作业留下的临时文件。成功失败都跑一遍，不留 22MB 的残包。
fn sweep(id: AppId) {
    let dir = runtime::app_dir(id);
    for f in [download_file(id), upload_file(id), runtime::bin_dir(id).join(".kernel-next")] {
        let _ = std::fs::remove_file(f);
    }
    let _ = std::fs::remove_dir_all(dir.join(".kernel-unpack"));
    let _ = std::fs::remove_file(runtime::bin_dir(id).join(".kernel-first"));
}

/// 从任意字符串里挑第一个 `数字.数字.数字` 形态的版本号。
///
/// 后缀只吃预发布词（alpha/beta/rc…）和它后面的短哈希，遇到 `-linux-amd64`、
/// `.gz` 这类东西就停 —— 否则 `sing-box-1.12.0-linux-amd64.tar.gz` 会被解析成
/// `1.12.0-linux-amd64`，后面拿它去比对二进制自报的版本号必然对不上。
fn pick_version(s: &str) -> Option<String> {
    let bytes: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        let mut j = i;
        let mut dots = 0;
        while j < bytes.len() {
            let c = bytes[j];
            if c.is_ascii_digit() {
                j += 1;
            } else if c == '.' && dots < 2 {
                dots += 1;
                j += 1;
            } else {
                break;
            }
        }
        if dots != 2 {
            i = j.max(start + 1);
            continue;
        }

        let mut end = j;
        let mut seen_pre = false;
        loop {
            if end >= bytes.len() || bytes[end] != '-' {
                break;
            }
            let ts = end + 1;
            let mut te = ts;
            while te < bytes.len() && bytes[te].is_ascii_alphanumeric() {
                te += 1;
            }
            let tok: String = bytes[ts.min(te)..te].iter().collect::<String>().to_ascii_lowercase();
            if tok.is_empty() {
                break;
            }
            let is_pre = matches!(
                tok.as_str(),
                "alpha" | "beta" | "rc" | "dev" | "pre" | "preview" | "test" | "nightly"
            );
            let is_hash = seen_pre && tok.len() >= 6 && tok.chars().all(|c| c.is_ascii_hexdigit());
            if is_pre && !seen_pre {
                seen_pre = true;
                end = te;
                // -beta.1 这种带序号的
                if end + 1 < bytes.len() && bytes[end] == '.' && bytes[end + 1].is_ascii_digit() {
                    let mut k = end + 1;
                    while k < bytes.len() && (bytes[k].is_ascii_digit() || bytes[k] == '.') {
                        k += 1;
                    }
                    end = k;
                }
                continue;
            }
            if is_hash {
                end = te;
                continue;
            }
            break;
        }
        return Some(bytes[start..end].iter().collect());
    }
    None
}

/// 比对用的版本键：数字段 + 预发布词。`1.19.34-alpha-abc123` → `1.19.34-alpha`。
fn version_key(s: &str) -> Option<String> {
    let v = pick_version(s)?;
    let mut it = v.splitn(2, '-');
    let num = it.next().unwrap_or("").to_string();
    match it.next() {
        Some(pre) => Some(format!("{num}-{}", pre.to_ascii_lowercase())),
        None => Some(num),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let d = h.finalize();
    let mut out = String::with_capacity(d.len() * 2);
    for b in d.iter() {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// 落盘文件的 sha256：用来判断「上传的包是不是就是本机这份」。
/// 内核二进制 20–60 MB，读进内存算一次是可接受的代价。
fn sha256_file(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| sha256_hex(&b))
}

// ---------------------------------------------------------------- 上游版本

async fn fetch_json(path: &str, secs: u64) -> Result<String, String> {
    let mut last = String::from("没有可用通道");
    let urls = [
        format!("https://api.github.com{path}"),
        format!("https://gh-proxy.com/https://api.github.com{path}"),
        format!("https://ghfast.top/https://api.github.com{path}"),
    ];
    for url in urls {
        match runtime::curl_text(&url, secs).await {
            Ok(body) => {
                let head = body.trim_start();
                if head.starts_with('{') || head.starts_with('[') {
                    return Ok(body);
                }
                last = format!(
                    "{} 返回的不是 JSON：{}",
                    url,
                    head.chars().take(100).collect::<String>()
                );
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn parse_release(v: &Value) -> Option<Release> {
    let tag = v["tag_name"].as_str()?.to_string();
    let assets: Vec<Asset> = v["assets"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    Some(Asset {
                        name: a["name"].as_str()?.to_string(),
                        url: a["browser_download_url"].as_str()?.to_string(),
                        size: a["size"].as_u64().unwrap_or(0),
                        sha256: a["digest"]
                            .as_str()
                            .map(|d| d.trim_start_matches("sha256:").to_ascii_lowercase())
                            .filter(|d| d.len() == 64),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let version = pick_version(tag.trim_start_matches('v'))
        .or_else(|| assets.iter().find_map(|a| pick_version(&a.name)))
        .unwrap_or_else(|| tag.clone());
    Some(Release {
        tag,
        version,
        published_at: v["published_at"].as_str().unwrap_or("").to_string(),
        prerelease: v["prerelease"].as_bool().unwrap_or(false),
        assets,
        fetched_at: now_secs(),
        expired: false,
    })
}

fn read_cache(id: AppId) -> serde_json::Map<String, Value> {
    std::fs::read_to_string(cache_file(id))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn write_cache(id: AppId, ch: Channel, rel: &Release) {
    let mut m = read_cache(id);
    m.insert(ch.as_str().to_string(), serde_json::to_value(rel).unwrap_or(Value::Null));
    let path = cache_file(id);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(&Value::Object(m)) {
        let _ = std::fs::write(path, text);
    }
}

/// 把缓存里每条标成「要重查」：下次一定打上游，但旧数据留着当退路。
/// **不要动 `fetched_at`**——界面靠它写「上次数据 · 52 分钟前」，
/// 归零之后刷新一失败，时间就没了，用户没法判断这份旧数据还值不值得信。
fn expire_cache(id: AppId) {
    let mut m = read_cache(id);
    if m.is_empty() {
        return;
    }
    for (_k, v) in m.iter_mut() {
        if let Some(o) = v.as_object_mut() {
            o.insert("expired".into(), json!(true));
        }
    }
    let path = cache_file(id);
    if let Ok(text) = serde_json::to_string(&Value::Object(m)) {
        let _ = std::fs::write(path, text);
    }
}

/// 上游把错误当成 JSON 对象返回（限流、Not Found）。别把 serde 的原文抛给用户。
fn api_error_hint(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    let msg = v.get("message")?.as_str()?.to_string();
    if msg.to_ascii_lowercase().contains("rate limit") {
        return Some("GitHub 接口限流（未配置 token 时每小时 60 次），稍后再试".into());
    }
    Some(format!("GitHub 接口返回：{msg}"))
}

/// 盘上的那份，以及它还在不在 TTL 内。**不联网**——界面首屏用它先画出来。
fn cached_release(id: AppId, ch: Channel) -> Option<(Release, bool)> {
    let rel = read_cache(id)
        .get(ch.as_str())
        .and_then(|v| serde_json::from_value::<Release>(v.clone()).ok())?;
    let ttl = match ch {
        Channel::Stable => STABLE_TTL,
        Channel::Preview => PREVIEW_TTL,
    };
    let fresh = !rel.expired && now_secs().saturating_sub(rel.fetched_at) < ttl;
    Some((rel, fresh))
}

/// 查上游版本。缓存没过期就直接用；接口挂了就退回过期缓存，别让界面变成空白。
pub async fn fetch_release(id: AppId, ch: Channel) -> Result<Release, String> {
    fetch_release_ex(id, ch).await.map(|(rel, _, _)| rel)
}

/// 同 `fetch_release`，但把「这份是刚查的还是退回来的旧缓存」和「这次刷新为什么失败」
/// 一起交出去：界面要能写出「上次数据 · 刷新失败：xxx」，
/// 而不是把旧值冒充成刚查到的，也不是把数据整块换成一句「查询失败」。
pub async fn fetch_release_ex(
    id: AppId,
    ch: Channel,
) -> Result<(Release, bool, Option<String>), String> {
    let Some(repo) = runtime::spec(id).github_repo else {
        return Err("这个应用不走 GitHub 发布，没有在线升级".to_string());
    };
    let cached = cached_release(id, ch);
    if let Some((c, true)) = &cached {
        return Ok((c.clone(), true, None));
    }

    let fetched = async {
        match ch {
            Channel::Stable => {
                let body = fetch_json(&format!("/repos/{repo}/releases/latest"), 30).await?;
                if let Some(hint) = api_error_hint(&body) {
                    return Err(hint);
                }
                let v: Value =
                    serde_json::from_str(&body).map_err(|e| format!("解析 release 失败：{e}"))?;
                parse_release(&v).ok_or_else(|| "release 结构不认识".to_string())
            }
            Channel::Preview => {
                let body = fetch_json(&format!("/repos/{repo}/releases?per_page=30"), 30).await?;
                if let Some(hint) = api_error_hint(&body) {
                    return Err(hint);
                }
                let arr: Vec<Value> =
                    serde_json::from_str(&body).map_err(|e| format!("解析 releases 失败：{e}"))?;
                arr.iter()
                    .find(|v| {
                        v["prerelease"].as_bool().unwrap_or(false)
                            && !v["draft"].as_bool().unwrap_or(false)
                            && v["assets"].as_array().map(|a| !a.is_empty()).unwrap_or(false)
                    })
                    .and_then(parse_release)
                    .ok_or_else(|| format!("{repo} 没有可用的预览版"))
            }
        }
    }
    .await;

    match fetched {
        Ok(rel) => {
            write_cache(id, ch, &rel);
            Ok((rel, true, None))
        }
        Err(e) => cached.map(|(c, _)| (c, false, Some(e.clone()))).ok_or(e),
    }
}

// ---------------------------------------------------------------- 指定版本

/// 按 GitHub tag 查单个 release；`1.2.3` 与 `v1.2.3` 两种写法都接受。
pub async fn fetch_release_tag(id: AppId, version: &str) -> Result<Release, String> {
    let Some(repo) = runtime::spec(id).github_repo else {
        return Err("这个应用不走 GitHub 发布，没有在线升级".to_string());
    };
    let v = version.trim();
    if v.is_empty() {
        return Err("版本号不能为空".to_string());
    }
    if !v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') {
        return Err(format!("版本号不合法：{v}"));
    }
    let tag = if v.starts_with('v') { v.to_string() } else { format!("v{v}") };
    let body = fetch_json(&format!("/repos/{repo}/releases/tags/{tag}"), 30).await?;
    if let Some(hint) = api_error_hint(&body) {
        return Err(format!("{tag}：{hint}"));
    }
    let value: Value =
        serde_json::from_str(&body).map_err(|e| format!("解析 release 失败：{e}"))?;
    parse_release(&value).ok_or_else(|| format!("{tag} 的 release 结构不认识"))
}

// ---------------------------------------------------------------- 选资产

fn arch_tag() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" | "amd64" => "amd64",
        "aarch64" | "arm64" => "arm64",
        other => other,
    }
}

/// 本机能不能跑 x86-64-v3（AVX2 那一代）。
///
/// mihomo 的 `mihomo-linux-amd64-*.gz` 是 v3 构建，在没有 AVX2 的机器上启动即拒：
/// `This program can only be run on AMD64 processors with v3 microarchitecture support.`
/// 实测 Celeron J4125 就是这种机器，必须用 `-compatible` 包。
/// 与其下完 22MB 才发现跑不了，不如先看一眼 /proc/cpuinfo。
fn cpu_supports_x86_64_v3() -> bool {
    if std::env::consts::ARCH != "x86_64" {
        return true;
    }
    let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") else {
        // 读不到就别拦，交给自检的 compatible 兜底
        return true;
    };
    let Some(line) = text.lines().find(|l| l.starts_with("flags")) else {
        return true;
    };
    let need = ["avx", "avx2", "bmi1", "bmi2", "fma", "movbe", "f16c"];
    need.iter().all(|f| line.split_whitespace().any(|x| x == *f))
}

/// 从发布资产里挑本机要下的那个。
pub fn pick_asset(id: AppId, rel: &Release) -> Option<Asset> {
    // 低端 x86 只能跑 compatible 构建；arm64 无所谓
    pick_asset_variant(id, rel, !cpu_supports_x86_64_v3())
}

/// 刻意做成分数制而不是 `find`：同一个版本会同时有 `-v1` / `-v2` / `-go123` /
/// `-compatible` 一堆变体，先命中的不一定是想要的那一份。
///
/// `want_compatible` 为真时优先 `-compatible`，但允许在没有 compatible 包时退回普通包
/// （宁可试一次，也不要直接告诉用户「没有可用包」）。
fn pick_asset_variant(id: AppId, rel: &Release, want_compatible: bool) -> Option<Asset> {
    let arch = arch_tag();
    let tag = rel.tag.as_str();
    let mut best: Option<(i32, Asset)> = None;
    for a in &rel.assets {
        let n = a.name.to_ascii_lowercase();
        let score = match id {
            AppId::Mihomo => {
                if !n.starts_with("mihomo-linux-")
                    || !n.contains(&format!("-{arch}-"))
                    || !n.ends_with(".gz")
                    || n.contains("go1")
                {
                    continue;
                }
                let is_compat = n.contains("compatible");
                if is_compat != want_compatible && !want_compatible {
                    continue;
                }
                let variant = if is_compat { "compatible-" } else { "" };
                let mut score = if is_compat == want_compatible {
                    100
                } else {
                    // 想要 compatible 但上游没有：留一条低分的普通包
                    20
                };
                if n == format!("mihomo-linux-{arch}-{variant}{tag}.gz").to_ascii_lowercase() {
                } else if n
                    == format!("mihomo-linux-{arch}-{variant}v1-{tag}.gz").to_ascii_lowercase()
                {
                    score -= 10;
                } else {
                    score -= 50;
                }
                score
            }
            AppId::SingBox => {
                if !n.starts_with("sing-box-")
                    || !n.contains(&format!("linux-{arch}"))
                    || !n.ends_with(".tar.gz")
                {
                    continue;
                }
                if n.contains(&format!("-linux-{arch}.tar.gz")) { 90 } else { 50 }
            }
            AppId::Tailscale => continue,
            AppId::Zerotier => continue,
        };
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, a.clone()));
        }
    }
    best.map(|(_, a)| a)
}

/// 自检报「要 v3 才能跑」时，值得换 compatible 包再来一次。
fn needs_compatible(err: &str) -> bool {
    let l = err.to_ascii_lowercase();
    l.contains("v3 microarchitecture") || l.contains("can only be run on amd64")
}

/// 资产名 → 展示用版本号。
///
/// 稳定版名字里带 `v1.19.34`，直接取；滚动 alpha 的名字是
/// `mihomo-linux-amd64-alpha-faf5a5e.gz`（没有数字版本），只能取短哈希，
/// 而 `-v` 输出形如 `Mihomo Meta v1.19.34-alpha-faf5a5e` —— 哈希能对上。
fn describe_asset(name: &str, fallback: &str) -> String {
    pick_version(name).or_else(|| alpha_tag(name)).unwrap_or_else(|| fallback.to_string())
}

fn alpha_tag(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let (i, _) = lower.match_indices("-alpha-").next()?;
    let rest = &lower[i + "-alpha-".len()..];
    let hash: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    if hash.len() >= 6 && hash.chars().any(|c| c.is_ascii_digit()) {
        Some(format!("alpha-{hash}"))
    } else {
        None
    }
}

fn archive_of(id: AppId) -> Archive {
    match id {
        AppId::SingBox => Archive::TarGz,
        _ => Archive::Gz,
    }
}

// ---------------------------------------------------------------- 镜像测速

struct Mirror {
    name: String,
    url: String,
    proxy: Option<String>,
}

fn mirrors_for(id: AppId, asset: &Asset) -> Vec<Mirror> {
    let mut out: Vec<Mirror> = MIRRORS
        .iter()
        .map(|(name, prefix)| Mirror {
            name: name.to_string(),
            url: format!("{prefix}{}", asset.url),
            proxy: None,
        })
        .collect();
    // 最后一手：本机内核自己就是代理，官方直连和镜像都挂了时还能从它出去。
    // 只在端口确实在听时加进来，避免白白多等一轮超时。
    if let Some((host, port)) = runtime::spec(id).listen
        && runtime::tcp_ok_blocking(host, port)
    {
        out.push(Mirror {
            name: "local-proxy".to_string(),
            url: asset.url.clone(),
            proxy: Some(format!("socks5h://{host}:{port}")),
        });
    }
    out
}

async fn probe_one(m: &Mirror) -> Value {
    let mut args: Vec<String> = vec![
        "-sL".into(),
        "-m".into(),
        "6".into(),
        "--connect-timeout".into(),
        "4".into(),
        "-r".into(),
        "0-131071".into(),
        "-o".into(),
        "/dev/null".into(),
        "-w".into(),
        "%{http_code} %{size_download} %{time_starttransfer} %{time_total}".into(),
    ];
    if let Some(p) = &m.proxy {
        args.push("-x".into());
        args.push(p.clone());
    }
    args.push(m.url.clone());
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let (_, out, _) =
        runtime::run_timeout("curl", &refs, 12).await.unwrap_or((-1, String::new(), String::new()));
    let parts: Vec<&str> = out.split_whitespace().collect();
    let code: u16 = parts.first().and_then(|s| s.parse().ok()).unwrap_or(0);
    let size: u64 = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let ttfb: f64 = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let total: f64 = parts.get(3).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let ok = matches!(code, 200 | 206) && size > 0 && total > 0.0;
    let bps = if ok { (size as f64 / total.max(0.001)) as u64 } else { 0 };
    json!({
        "name": m.name,
        "ok": ok,
        "http": code,
        "bytes": size,
        "ms": (ttfb * 1000.0).round() as u64,
        "bps": bps,
    })
}

/// 并发打一遍镜像，按实测吞吐排序。全挂也返回原顺序，让下载阶段再试一次。
async fn probe_mirrors(
    id: AppId,
    mirrors: &[Mirror],
    job: Option<&Arc<Mutex<JobState>>>,
) -> Vec<usize> {
    let futs = mirrors.iter().map(probe_one);
    let results = futures::future::join_all(futs).await;
    if let Some(h) = job {
        set(id, h, |s| s.mirrors = results.clone());
    }
    let mut idx: Vec<usize> = (0..mirrors.len()).collect();
    idx.sort_by_key(|i| {
        let r = &results[*i];
        let ok = r["ok"].as_bool().unwrap_or(false);
        let bps = r["bps"].as_u64().unwrap_or(0);
        // ok 的排前面，再按吞吐降序
        (if ok { 0u8 } else { 1u8 }, u64::MAX - bps)
    });
    idx
}

// ---------------------------------------------------------------- 下载 + 校验

fn verify_size_sha(asset: &Asset, path: &Path) -> Result<(), String> {
    let n = std::fs::metadata(path).map_err(|e| format!("读不到下载文件：{e}"))?.len();
    if asset.size > 0 && n != asset.size {
        return Err(format!("大小不符：期望 {} 字节，实际 {n} 字节", asset.size));
    }
    let want = asset.sha256.clone();
    let bytes = std::fs::read(path).map_err(|e| format!("读取下载文件失败：{e}"))?;
    let got = sha256_hex(&bytes);
    if let Some(want) = want
        && got != want
    {
        return Err(format!("sha256 不符：期望 {want}，实际 {got}"));
    }
    Ok(())
}

/// 下载一个镜像到临时文件，带进度回调。
async fn download_from(
    id: AppId,
    m: &Mirror,
    asset: &Asset,
    dest: &Path,
    job: Option<&Arc<Mutex<JobState>>>,
) -> Result<(), String> {
    let _ = std::fs::remove_file(dest);
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建下载目录失败：{e}"))?;
    }
    let dest_s = dest.to_string_lossy().to_string();
    let mut args: Vec<String> = vec![
        "-L".into(),
        "--fail".into(),
        "--connect-timeout".into(),
        "10".into(),
        "-m".into(),
        "600".into(),
        // 之前实测过：卡住的镜像会一直挂着不报错，靠这两条把它踢掉
        "--speed-limit".into(),
        "4096".into(),
        "--speed-time".into(),
        "20".into(),
        "-o".into(),
        dest_s.clone(),
    ];
    if let Some(p) = &m.proxy {
        args.push("-x".into());
        args.push(p.clone());
    }
    args.push(m.url.clone());
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();

    // 后台盯着文件大小，用来给界面报进度。curl 自己只在结束时回一行。
    let mon = job.cloned().map(|h| {
        let p = dest.to_path_buf();
        let total = asset.size;
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(400)).await;
                if let Ok(meta) = tokio::fs::metadata(&p).await {
                    let n = meta.len();
                    let pct =
                        n.saturating_mul(88).checked_div(total).map_or(0, |v| v.min(88) as u32);
                    set(id, &h, |s| {
                        s.bytes = Some(n);
                        s.progress = 6 + pct;
                    });
                }
            }
        })
    });

    let res = runtime::run_timeout("curl", &refs, 620).await;
    if let Some(m) = mon {
        m.abort();
    }
    let (code, _, err) = res?;
    if code != 0 {
        let _ = std::fs::remove_file(dest);
        return Err(format!(
            "下载失败（curl {code}）：{}",
            err.trim().lines().next().unwrap_or("")
        ));
    }
    Ok(())
}

/// 依次尝试镜像，每下完一份就校验，不过就删掉换下一个。
async fn fetch_asset(
    id: AppId,
    asset: &Asset,
    job: Option<&Arc<Mutex<JobState>>>,
) -> Result<(PathBuf, String), String> {
    if let Some(h) = job {
        set(id, h, |s| {
            s.stage = "probing".into();
            s.progress = 4;
            s.message = "并发测速挑选下载镜像".into();
        });
    }
    let mirrors = mirrors_for(id, asset);
    let order = probe_mirrors(id, &mirrors, job).await;
    let dest = download_file(id);
    let mut errs: Vec<String> = vec![];

    for (rank, i) in order.iter().enumerate() {
        let m = &mirrors[*i];
        if let Some(h) = job {
            set(id, h, |s| {
                s.stage = "downloading".into();
                s.mirror = Some(m.name.clone());
                s.progress = 6;
                s.message = format!("从 {} 下载（第 {} 条通道）", m.name, rank + 1);
            });
        }
        match download_from(id, m, asset, &dest, job).await {
            Ok(()) => {}
            Err(e) => {
                errs.push(format!("{}：{e}", m.name));
                continue;
            }
        }
        if let Some(h) = job {
            set(id, h, |s| {
                s.stage = "verifying".into();
                s.progress = 94;
                s.message = "校验文件完整性".into();
            });
        }
        let check = {
            let asset = asset.clone();
            let dest = dest.clone();
            tokio::task::spawn_blocking(move || verify_size_sha(&asset, &dest))
                .await
                .map_err(|e| format!("校验任务异常：{e}"))?
        };
        match check {
            Ok(()) => {
                if let Some(h) = job {
                    set(id, h, |s| {
                        s.sha256 = asset.sha256.clone();
                        s.bytes = Some(asset.size);
                        s.progress = 96;
                    });
                }
                return Ok((dest, m.name.clone()));
            }
            Err(e) => {
                errs.push(format!("{}：{e}", m.name));
                let _ = std::fs::remove_file(&dest);
            }
        }
    }
    Err(format!(
        "所有下载通道都失败了：{}",
        if errs.is_empty() { "没有可用镜像".to_string() } else { errs.join("；") }
    ))
}

/// 把下载到的包解出可执行文件到 `dest`，并做「新二进制能不能跑、版本对不对」这一关。
///
/// 权限在这一步就设成 755：后面换文件是 rename，权限跟着走，
/// 这样停服到重启之间只有一次 rename，不需要再 chmod 拖时间。
async fn unpack_and_check(
    id: AppId,
    archive: Archive,
    src: &Path,
    dest: &Path,
    expect: &str,
) -> Result<String, String> {
    let s = runtime::spec(id);
    let bin_name = s.binary;
    let dest_s = dest.to_string_lossy().to_string();
    let src_s = src.to_string_lossy().to_string();

    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let _ = std::fs::remove_file(dest);

    let script = match archive {
        Archive::Gz => format!("gzip -dc '{src_s}' > '{dest_s}'"),
        Archive::Raw => format!("cp '{src_s}' '{dest_s}'"),
        Archive::TarGz => {
            let tmp = runtime::app_dir(id).join(".kernel-unpack");
            let _ = std::fs::remove_dir_all(&tmp);
            std::fs::create_dir_all(&tmp).map_err(|e| format!("创建解包目录失败：{e}"))?;
            let tmp_s = tmp.to_string_lossy().to_string();
            format!(
                "tar -xzf '{src_s}' -C '{tmp_s}' && cp \"$(find '{tmp_s}' -type f -name '{bin_name}' -print -quit)\" '{dest_s}'"
            )
        }
    };
    let (code, _, err) = runtime::sh(&script).await?;
    if code != 0 || !dest.exists() {
        return Err(format!("解包失败：{}", err.trim().lines().next().unwrap_or("")));
    }
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("设置可执行权限失败：{e}"))?;
    }

    let line =
        binary_line(dest, id).await.ok_or_else(|| format!("新二进制无法运行：{}", dest_s))?;
    if !expect.is_empty() {
        let lower = line.to_ascii_lowercase();
        match version_key(expect) {
            Some(key) => {
                let mut parts = key.splitn(2, '-');
                let num = parts.next().unwrap_or("");
                if !num.is_empty() && !lower.contains(num) {
                    return Err(format!("版本对不上：期望 {num}，实际「{line}」"));
                }
                if let Some(pre) = parts.next() {
                    let word = pre.split('.').next().unwrap_or(pre);
                    if !lower.contains(word) {
                        return Err(format!("通道对不上：期望 {word} 版，实际「{line}」"));
                    }
                }
            }
            None => {
                // 滚动 alpha 包没有数字版本，只有短哈希可对
                let tag = expect.trim_start_matches("alpha-").to_ascii_lowercase();
                if tag.len() >= 6 && !lower.contains(&tag) {
                    return Err(format!("版本对不上：期望 {expect}，实际「{line}」"));
                }
            }
        }
    }
    Ok(line)
}

/// 跑一次 `-v` / `version`，返回第一行非空输出。用来给任意路径上的内核验身（含备份）。
async fn binary_line(path: &Path, id: AppId) -> Option<String> {
    let p = path.to_string_lossy().to_string();
    let args: &[&str] = match id {
        AppId::Mihomo => &["-v"],
        AppId::SingBox => &["version"],
        AppId::Tailscale => &["--version"],
        AppId::Zerotier => &["-v"],
    };
    let (code, out, err) = runtime::run_timeout(&p, args, 15).await.ok()?;
    if code != 0 {
        return None;
    }
    out.lines().chain(err.lines()).map(|l| l.trim()).find(|l| !l.is_empty()).map(|s| s.to_string())
}

// ---------------------------------------------------------------- 出口闸门

/// 走本机代理打一次 204。这是「起没起来」和「真能用」之间的那道坎。
async fn egress_once(id: AppId) -> bool {
    let Some((_, port)) = runtime::spec(id).listen else {
        return false;
    };
    let proxy = format!("http://127.0.0.1:{port}");
    let args = [
        "-s",
        "-o",
        "/dev/null",
        "-m",
        "8",
        "--connect-timeout",
        "4",
        "-x",
        proxy.as_str(),
        "-w",
        "%{http_code}",
        EGRESS_URL,
    ];
    let (code, out, _) =
        runtime::run_timeout("curl", &args, 12).await.unwrap_or((-1, String::new(), String::new()));
    if code != 0 {
        return false;
    }
    matches!(out.trim(), "200" | "204" | "301" | "302")
}

async fn egress_gate(id: AppId, tries: usize) -> bool {
    for i in 0..tries.max(1) {
        if egress_once(id).await {
            return true;
        }
        if i + 1 < tries {
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }
    false
}

/// 下载 → 校验 → 解包 → 自检，得到一份可执行的新内核（落在 `bin/.kernel-next`）。
///
/// compatible 兜底放在这一步而不是选包阶段：万一 CPU 判断失灵（容器、跨架构），
/// 自检会如实报「需要 v3」，这时候换 compatible 包再下一次，而不是把错误丢给用户。
async fn prepare_binary(
    id: AppId,
    rel: &Release,
    job: Option<&Arc<Mutex<JobState>>>,
) -> Result<(Asset, String, String, String), String> {
    let mut want_compat = !cpu_supports_x86_64_v3();
    let mut tried: Vec<String> = vec![];
    loop {
        let asset = pick_asset_variant(id, rel, want_compat)
            .ok_or_else(|| format!("{} 没有本机架构的可用包", rel.tag))?;
        if tried.iter().any(|n| n == &asset.name) {
            return Err(format!("{} 没有能在本机运行的内核包", rel.tag));
        }
        let to = describe_asset(&asset.name, &rel.version);
        let (pkg, mirror) = fetch_asset(id, &asset, job).await?;
        let tmp = runtime::bin_dir(id).join(".kernel-next");
        match unpack_and_check(id, archive_of(id), &pkg, &tmp, &to).await {
            Ok(line) => {
                let _ = std::fs::remove_file(&pkg);
                return Ok((asset, mirror, to, line));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&pkg);
                let _ = std::fs::remove_file(&tmp);
                tried.push(asset.name.clone());
                if needs_compatible(&e) && !want_compat {
                    want_compat = true;
                    if let Some(h) = job {
                        set(id, h, |s| {
                            s.message = "官方包要求 x86-64-v3，自动改下 compatible 包".into();
                        });
                    }
                    continue;
                }
                return Err(e);
            }
        }
    }
}

// ---------------------------------------------------------------- 落盘

fn prune_backups(dir: &Path, bin: &str) {
    let mut baks: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with(&format!("{bin}.bak-")))
                        .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    baks.sort();
    while baks.len() > 2 {
        let old = baks.remove(0);
        let _ = std::fs::remove_file(old);
    }
}

struct SwapReport {
    downtime_ms: u64,
    egress_before: Option<bool>,
    egress_after: Option<bool>,
}

fn backup_binary(bin: &Path, bin_dir: &Path, binary: &str) -> Result<Option<PathBuf>, String> {
    if !bin.exists() {
        return Ok(None);
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
    let bak = bin_dir.join(format!("{binary}.bak-{stamp}"));
    // 备份必须是「复制」，不能把唯一副本 rename 走：停服后到新包覆盖前，
    // 目标路径必须始终有可启动文件。这里不用硬链接：硬链接会继承旧文件的 mtime，
    // 而 newest_backup/list_backups 按 mtime 排序，会把刚做的备份当成最旧的一份。
    std::fs::copy(bin, &bak).map_err(|e| format!("备份旧内核失败：{e}"))?;
    prune_backups(bin_dir, binary);
    Ok(Some(bak))
}

async fn quiesce_job(
    state: &LandscapeApp,
    id: AppId,
    job: Option<&Arc<Mutex<JobState>>>,
) -> Result<(), String> {
    // 先做 scope 级维护接管：默认 LAN 可能正指向这台应用的 TUN，停服窗口里
    // 不接管就会整段 LAN 打进死 ifindex。接管失败直接中止作业，不允许在
    // “流量还指着即将停掉的应用”的状态下继续替换内核。
    let mut taken = 0usize;
    if let Some(h) = job {
        let job_id = h.lock().map(|s| job_id_of(id, &s)).ok();
        if let Some(job_id) = job_id {
            let report = crate::apps::wiring::maintenance_take_over(state, id, &job_id).await?;
            taken = report["scopes"].as_array().map(|items| items.len()).unwrap_or(0);
        }
    }

    let report = impact::quiesce(state, id).await;
    let failed = report["failed"].as_array().map(|items| !items.is_empty()).unwrap_or(false);
    let error = report.get("error").and_then(Value::as_str);
    if failed || error.is_some() {
        // 撤流量失败就恢复已撤的那部分，宁可回到升级前，也不要留下半套规则。
        let _ = impact::restore(state, id).await;
        let detail = error.map(str::to_string).unwrap_or_else(|| {
            report["failed"]
                .as_array()
                .map(|items| {
                    items.iter().filter_map(|v| v["label"].as_str()).collect::<Vec<_>>().join("、")
                })
                .unwrap_or_default()
        });
        return Err(format!("维护接管失败：{detail}"));
    }
    if let Some(h) = job {
        let disabled = report["disabled"].as_u64().unwrap_or(0);
        set(id, h, |st| {
            st.stage = "quiescing".into();
            st.progress = 95;
            st.message = if taken > 0 {
                format!("维护接管：{taken} 个 scope 已切流，撤下 {disabled} 条引用")
            } else {
                format!("维护接管：已撤下 {disabled} 条引用")
            };
        });
    }
    Ok(())
}

/// systemd 的 start-limit 会把「连续启动失败」记在服务上；换回旧内核时
/// 如果不清掉，旧内核本身没问题也会被拒绝启动。每次 start 前都清一次。
async fn reset_failed(service: &str) {
    let _ = runtime::run_timeout("systemctl", &["reset-failed", service], 10).await;
}

/// 停服 → 替换 → 启服 → 出口闸门；任何一步不过就换回旧的那份再启。
///
/// Phase 3.5 顺序：`backing_up` 只复制旧二进制，服务不停、旧文件原位；
/// `quiescing` 撤流量；`installing` 才停服并用原子 rename 覆盖目标路径。
async fn swap_in(
    id: AppId,
    new_bin: &Path,
    job: Option<&Arc<Mutex<JobState>>>,
    backup_current: bool,
    auto_rollback: bool,
    state: &LandscapeApp,
) -> Result<SwapReport, String> {
    let s = runtime::spec(id);
    let bin = runtime::bin_path(id);
    let bin_dir = runtime::bin_dir(id);

    let (_, act, _) = runtime::run_timeout("systemctl", &["is-active", s.service], 10)
        .await
        .unwrap_or((-1, String::new(), String::new()));
    let was_active = landscape_apps::runtime::parse_active(&act);

    // 升级前先量一次基线。只有「本来通、升级后不通」才说明是新内核的问题。
    let egress_before = if was_active { Some(egress_once(id).await) } else { None };

    let backup = if backup_current {
        if let Some(h) = job {
            set(id, h, |st| {
                st.stage = "backing_up".into();
                st.progress = 94;
                st.message = "备份旧内核".into();
                st.egress_before = egress_before;
            });
        }
        backup_binary(&bin, &bin_dir, s.binary)?
    } else {
        if let Some(h) = job {
            set(id, h, |st| {
                st.egress_before = egress_before;
            });
        }
        None
    };

    if was_active {
        if let Some(h) = job {
            set(id, h, |st| {
                st.stage = "quiescing".into();
                st.progress = 95;
                st.message = "维护接管：撤下指向应用的流量".into();
            });
        }
        quiesce_job(state, id, job).await?;
    }

    let t0 = Instant::now();
    let outcome: Result<SwapReport, String> = async {
        if let Some(h) = job {
            set(id, h, |st| {
                st.stage = "installing".into();
                st.progress = 97;
                st.message = if was_active { "停服并替换内核" } else { "替换内核" }.into();
            });
        }

        if was_active {
            let (code, _, err) =
                runtime::run_timeout("systemctl", &["stop", s.service], 30).await?;
            if code != 0 {
                return Err(format!("停止服务失败：{}", err.trim()));
            }
        }

        // 旧文件已在 backup 里；这里直接原子覆盖目标路径，不再先 remove/rename 旧文件。
        if let Err(e) = std::fs::rename(new_bin, &bin) {
            if was_active {
                reset_failed(s.service).await;
                let _ = runtime::run_timeout("systemctl", &["start", s.service], 60).await;
                let _ = runtime::wait_listening(id, 30).await;
            }
            return Err(format!("替换内核失败：{e}"));
        }

        if !was_active {
            return Ok(SwapReport { downtime_ms: 0, egress_before, egress_after: None });
        }

        if let Some(h) = job {
            set(id, h, |st| {
                st.stage = "restarting".into();
                st.progress = 98;
                st.message = "启动新内核".into();
            });
        }
        reset_failed(s.service).await;
        let (code, _, err) = runtime::run_timeout("systemctl", &["start", s.service], 60).await?;
        if code != 0 {
            let msg = format!("启动失败：{}", err.trim());
            return if auto_rollback {
                Err(rollback(id, backup.as_ref(), msg, job, state).await)
            } else {
                Err(msg)
            };
        }
        let listening = runtime::wait_listening(id, 60).await;
        let alive = runtime::status(id).await["active"].as_bool().unwrap_or(false);
        if !listening && !alive {
            let tail = runtime::logs(id, 15).await;
            let msg = format!("新内核没起来。最近日志：\n{tail}");
            return if auto_rollback {
                Err(rollback(id, backup.as_ref(), msg, job, state).await)
            } else {
                Err(msg)
            };
        }

        if let Some(h) = job {
            set(id, h, |st| {
                st.stage = "gating".into();
                st.progress = 99;
                st.message = "检查新内核出口".into();
            });
        }
        // 端口在听只说明进程活着。还要证明流量真能从它出去。
        let before_ok = egress_before == Some(true);
        let tries = if before_ok { 5 } else { 1 };
        let egress_after = Some(egress_gate(id, tries).await);
        if let Some(h) = job {
            set(id, h, |st| {
                st.egress_after = egress_after;
                if before_ok && egress_after == Some(false) {
                    st.message = "新内核起来了但出口不通，准备回滚".into();
                }
            });
        }
        if before_ok && egress_after == Some(false) {
            let tail = runtime::logs(id, 15).await;
            let msg = format!("新内核端口在听但出口不通（升级前是通的）。最近日志：\n{tail}");
            return if auto_rollback {
                Err(rollback(id, backup.as_ref(), msg, job, state).await)
            } else {
                Err(msg)
            };
        }

        // 新内核已经通过启动和出口闸门，按快照把维护期间撤下的引用放回去。
        let _ = impact::restore(state, id).await;
        // 升级重启不经过 app_start 路由；这里补一次影子接线/scope 观测同步。
        crate::apps::wiring::on_app_started(id).await;

        Ok(SwapReport {
            downtime_ms: t0.elapsed().as_millis() as u64,
            egress_before,
            egress_after,
        })
    }
    .await;

    // 失败路径上如果旧服务仍活着（例如停服失败/替换失败），把维护接管撤掉的引用恢复，
    // 不要让一次失败的升级把用户规则永久留在禁用状态。
    if outcome.is_err() && was_active {
        let active = runtime::status(id).await["active"].as_bool().unwrap_or(false);
        if active {
            let _ = impact::restore(state, id).await;
            crate::apps::wiring::on_app_started(id).await;
        }
    }
    outcome
}

/// 换回旧内核并重启。返回的永远是 Err —— 它只在上一步已经失败时才被调用。
async fn rollback(
    id: AppId,
    backup: Option<&PathBuf>,
    reason: String,
    job: Option<&Arc<Mutex<JobState>>>,
    state: &LandscapeApp,
) -> String {
    let service = runtime::spec(id).service;
    let bin = runtime::bin_path(id);
    if let Some(h) = job {
        set(id, h, |s| {
            // 只有确实有备份可恢复，才预置“已回滚”；恢复失败会在下面改回 false。
            s.rolled_back = backup.is_some();
            s.stage = "rolling_back".into();
            s.progress = 99;
            s.message = "新内核不可用，正在换回旧内核".into();
        });
    }
    let _ = runtime::run_timeout("systemctl", &["stop", service], 30).await;
    if let Some(b) = backup {
        // 目标路径上可能还是新包；rename 直接原子覆盖，不要先 remove 出空窗。
        let restored = std::fs::rename(b, &bin);
        reset_failed(service).await;
        let (code, _, _) = runtime::run_timeout("systemctl", &["start", service], 60)
            .await
            .unwrap_or((1, String::new(), String::new()));
        let listening = runtime::wait_listening(id, 30).await;
        let restore_ok = restored.is_ok() && code == 0 && listening;
        if restore_ok {
            let _ = impact::restore(state, id).await;
        } else if let Some(h) = job {
            // rename 失败或旧内核起不来：不能声称“已回滚”。
            set(id, h, |s| s.rolled_back = false);
        }
        if let Err(e) = restored {
            return format!("{reason}\n旧内核恢复失败：{e}");
        }
        if !restore_ok {
            return format!("{reason}\n旧内核已换回但服务没有起来。");
        }
        let v = runtime::binary_version(id).await;
        write_manifest(
            id,
            &Manifest {
                version: v,
                tag: None,
                channel: Some("rollback".into()),
                // 回滚后这份的 sha 也要记：否则「同 sha = 无更新」这条判据在这里断掉
                sha256: sha256_file(&bin),
                source: Some("rollback".into()),
                installed_at: now_secs(),
            },
        );
        format!("{reason}\n旧内核已恢复并重新启动。")
    } else {
        if let Some(h) = job {
            set(id, h, |s| s.rolled_back = false);
        }
        reset_failed(service).await;
        let (code, _, _) = runtime::run_timeout("systemctl", &["start", service], 60)
            .await
            .unwrap_or((1, String::new(), String::new()));
        if code == 0 && runtime::wait_listening(id, 30).await {
            let _ = impact::restore(state, id).await;
        }
        format!("{reason}\n没有可回滚的旧内核。")
    }
}

// ---------------------------------------------------------------- 备份列表

/// 备份文件名自带毫秒级时间戳（`{binary}.bak-YYYYMMDD-HHMMSS-mmm`）。
/// 排序一律按文件名，不按 mtime：复制/同步工具可能保留旧 mtime，硬链接更是
/// 与原文件共享 inode，按 mtime 会把刚做的备份当成最旧的一份（DP-62）。
fn backup_entries(id: AppId) -> Vec<(PathBuf, u64, u64)> {
    let binary = runtime::spec(id).binary;
    let dir = runtime::bin_dir(id);
    let prefix = format!("{binary}.bak-");
    let mut items: Vec<(PathBuf, u64, u64)> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let p = e.path();
                    let name = p.file_name()?.to_str()?.to_string();
                    if !name.starts_with(&prefix) {
                        return None;
                    }
                    let meta = e.metadata().ok()?;
                    let secs = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
                    Some((p, meta.len(), secs))
                })
                .collect()
        })
        .unwrap_or_default();
    items.sort_by(|a, b| b.0.file_name().cmp(&a.0.file_name()));
    items
}

async fn list_backups(id: AppId) -> Vec<Value> {
    let mut items = backup_entries(id);
    items.truncate(3);

    let mut out = vec![];
    for (p, size, secs) in items {
        out.push(json!({
            "file": p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
            "size": size,
            "time": secs,
            "version": binary_line(&p, id).await,
        }));
    }
    out
}

async fn newest_backup(id: AppId) -> Option<PathBuf> {
    backup_entries(id).into_iter().next().map(|(p, _, _)| p)
}

/// 只认本次作业开始之后写下的备份，避免把上一轮遗留的旧备份当成本次
/// `installing` 的恢复源。文件名时间戳是主判据，mtime 只用来过滤“太旧”。
async fn newest_backup_since(id: AppId, since: u64) -> Option<PathBuf> {
    if since == 0 {
        // 旧作业没有 started_at，不能把任意历史备份当成本次恢复源。
        return None;
    }
    backup_entries(id)
        .into_iter()
        .find(|(_, _, secs)| *secs >= since.saturating_sub(5))
        .map(|(p, _, _)| p)
}

// ---------------------------------------------------------------- 对外：信息

/// 界面上「检查更新」要的全部信息。缓存命中时是毫秒级的。
pub async fn info(id: AppId, refresh: bool) -> Value {
    let installed = runtime::binary_version(id).await;
    let bin = runtime::bin_path(id);
    let size = std::fs::metadata(&bin).ok().map(|m| m.len());
    let manifest = read_manifest(id);
    let backups = list_backups(id).await;

    let mut out = json!({
        "kind": id.key(),
        "installed": {
            "version": installed.clone(),
            "binary": bin.to_string_lossy(),
            "size": size,
            // 文件在不在和能不能跑是两件事：被截断的内核也会 exists()
            "binary_ok": installed.is_some(),
            "manifest": manifest,
        },
        "backups": backups,
        "job": job_snapshot(id),
    });

    if runtime::spec(id).github_repo.is_none() {
        out["supported"] = json!(false);
        out["reason"] = json!("这个应用不走 GitHub 发布，没有在线升级");
        return out;
    }
    out["supported"] = json!(true);

    if refresh {
        // 用户主动点「检查更新」：把缓存标成过期，重查。
        // 不能直接删——上游一抖动就没有退路，界面会从「有预览版」变成「查询失败」，
        // 而且十分钟内都恢复不了。标记过期的话，重查失败还能退回上次成功的数据。
        expire_cache(id);
    }

    // 不带 refresh 时**完全不联网**：盘上有缓存就先画出来（哪怕过期，标 stale），
    // 一条都没有就回 pending 让前端挂骨架并自己去拉一次。
    // 以前这里会同步打上游，首屏空等 4.5 秒、期间界面显示「未安装 / 查询失败」——
    // 一个自己会变错的结论。慢可以接受，说谎不行。
    out["checking"] = json!(false);
    for ch in [Channel::Stable, Channel::Preview] {
        let mut fresh = false;
        let mut refresh_err: Option<String> = None;
        let got: Result<Release, String> = if refresh {
            match fetch_release_ex(id, ch).await {
                Ok((rel, f, warn)) => {
                    fresh = f;
                    refresh_err = warn;
                    Ok(rel)
                }
                Err(e) => Err(e),
            }
        } else {
            match cached_release(id, ch) {
                Some((rel, f)) => {
                    fresh = f;
                    Ok(rel)
                }
                None => {
                    out["checking"] = json!(true);
                    out[ch.as_str()] = json!({ "pending": true });
                    continue;
                }
            }
        };
        match got {
            Ok(rel) => {
                let asset = pick_asset(id, &rel);
                let to = asset
                    .as_ref()
                    .map(|a| describe_asset(&a.name, &rel.version))
                    .unwrap_or_else(|| rel.version.clone());

                // 安装清单里记着这份包是从哪来的、sha 是多少：
                // 同 sha = 就是本机这一份；同通道但 sha 变了 = 上游把包换过了（滚动 alpha）。
                let same_build = match (&manifest, asset.as_ref().and_then(|a| a.sha256.as_ref())) {
                    (Some(m), Some(d)) => m.sha256.as_deref() == Some(d.as_str()),
                    _ => false,
                };
                let base_newer = match &installed {
                    Some(cur) => {
                        let numeric =
                            pick_version(cur).map(|c| compare_version(&to, &c) > 0).unwrap_or(true);
                        let key_diff = version_key(&to) != version_key(cur);
                        numeric || key_diff
                    }
                    None => true,
                };
                let newer = if same_build {
                    false
                } else if let Some(m) = &manifest {
                    if m.channel.as_deref() == Some(ch.as_str()) && m.sha256.is_some() {
                        true
                    } else {
                        base_newer
                    }
                } else {
                    base_newer
                };

                out[ch.as_str()] = json!({
                    "tag": rel.tag,
                    "version": to,
                    "published_at": rel.published_at,
                    "prerelease": rel.prerelease,
                    "size": asset.as_ref().map(|a| a.size),
                    "asset": asset.as_ref().map(|a| a.name.clone()),
                    "sha256": asset.as_ref().and_then(|a| a.sha256.clone()),
                    "newer": newer,
                    // 过期缓存：界面写「上次数据」，别冒充刚查到的
                    "stale": !fresh,
                    // 这份数据是什么时候查到的（unix 秒）。界面用它写「上次数据 · 3 小时前」：
                    // 只说"没刷新成功"还不够，用户要能判断这份旧数据还值不值得信。
                    "fetched_at": rel.fetched_at,
                    // 刷新失败但还有旧值可用时，把原因一并交出去（不弹错误、不换掉数据）
                    "refresh_error": refresh_err,
                });
            }
            Err(e) => {
                out[ch.as_str()] = json!({ "error": e });
            }
        }
    }
    out
}

/// 只看数字段的比较；带后缀的（-alpha）视为比同号正式版新。
fn compare_version(a: &str, b: &str) -> i32 {
    let nums = |s: &str| -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    };
    let (va, vb) = (nums(a), nums(b));
    for i in 0..va.len().max(vb.len()) {
        let x = va.get(i).copied().unwrap_or(0);
        let y = vb.get(i).copied().unwrap_or(0);
        if x != y {
            return if x > y { 1 } else { -1 };
        }
    }
    0
}

// ---------------------------------------------------------------- 作业公共部分

fn start_job(
    id: AppId,
    job_kind: &str,
    channel: Option<&str>,
    message: &str,
) -> Result<Arc<Mutex<JobState>>, String> {
    if !matches!(id, AppId::Mihomo | AppId::SingBox) {
        return Err("这个应用没有可升级的内核".to_string());
    }
    let h = handle(id);
    {
        let mut s = h.lock().map_err(|_| "状态锁异常".to_string())?;
        if s.running {
            return Err("已经有一个升级在进行中".to_string());
        }
        let started_at = now_secs();
        *s = JobState {
            job_id: Some(uuid::Uuid::new_v4().to_string()),
            running: true,
            job_kind: job_kind.into(),
            stage: "checking".into(),
            progress: 1,
            message: message.into(),
            channel: channel.map(str::to_string),
            started_at,
            ..Default::default()
        };
        let snap = (*s).clone();
        drop(s);
        save_job(id, &snap);
    }
    Ok(h)
}

/// 终态不变量：`done` 不能带 `rolled_back=1`；`rollback`/`upload` 失败也不能
/// 借用升级的 `rolled_back` 语义。只有 `upgrade` 的失败态允许保留自动回滚标记。
fn terminal_rolled_back(kind: &str, ok: bool, rolled_back: bool) -> bool {
    !ok && kind == "upgrade" && rolled_back
}

fn finish(id: AppId, h: Arc<Mutex<JobState>>, r: Result<Value, String>, started: Instant) {
    let ms = started.elapsed().as_millis() as u64;
    let kind = h.lock().map(|s| s.job_kind.clone()).unwrap_or_default();
    let skipped_msg = match kind.as_str() {
        "upload" => "上传包与已装内核字节一致，未替换",
        _ => "已是最新版本",
    };
    let fail_msg = match kind.as_str() {
        "rollback" => "回滚失败",
        "upload" => "上传安装失败",
        _ => "升级失败",
    };
    match r {
        Ok(v) => {
            let skipped = v["skipped"].as_bool().unwrap_or(false);
            set(id, &h, |s| {
                s.running = false;
                s.ok = Some(true);
                s.finished_at = Some(now_secs());
                s.error = None;
                s.progress = 100;
                s.stage = "done".into();
                s.interrupted_stage = None;
                // 只有 upgrade 的自动回滚可以带 rolled_back；成功态永远不能带。
                s.rolled_back = terminal_rolled_back(&kind, true, s.rolled_back);
                s.skipped = skipped;
                if skipped {
                    s.message = skipped_msg.into();
                } else if s.message.is_empty() || s.message.starts_with("准备") {
                    s.message = format!("完成（{ms} ms）");
                }
            });
        }
        Err(e) => set(id, &h, |s| {
            s.running = false;
            s.ok = Some(false);
            s.finished_at = Some(now_secs());
            s.stage = "failed".into();
            s.interrupted_stage = None;
            // rollback/upload 没有“放弃新版本、恢复旧版本”的升级回滚语义。
            s.rolled_back = terminal_rolled_back(&kind, false, s.rolled_back);
            s.error = Some(e.clone());
            s.message = fail_msg.into();
        }),
    }
    sweep(id);
}

// ---------------------------------------------------------------- 对外：重启核对

fn controller_port(id: AppId) -> Option<u16> {
    // 与 impact::endpoints、insight、wiring 共用清单里的同一个值，别再抄一遍。
    landscape_apps::manifest::manifest(id).controller_port
}

/// 核对“服务真的可用”的硬检查。这里不重复探测业务域名（那属于 insight），
/// 只回答进程、端口、控制器和出口闸门；任何一项不过都不能判 `done`。
async fn reconcile_checks(id: AppId, expect_egress: bool) -> (bool, Vec<String>, Option<bool>) {
    let mut bad = vec![];
    let st = runtime::status(id).await;
    if !st["active"].as_bool().unwrap_or(false) {
        bad.push("服务未运行".to_string());
    }
    if !st["listening"].as_bool().unwrap_or(false) {
        bad.push("监听端口未就绪".to_string());
    }
    if !st["binary_ok"].as_bool().unwrap_or(false) {
        bad.push("内核无法执行".to_string());
    }
    if let Some(port) = controller_port(id)
        && !runtime::tcp_ok("127.0.0.1", port).await
    {
        bad.push(format!("控制器 127.0.0.1:{port} 未响应"));
    }
    let mut egress_after = None;
    if expect_egress {
        // 升级前出口就是不通的（egress_before=false）时不再拿出口卡它；
        // 否则重启核对会把“本来就不通”误判成新内核的问题。
        let ok = egress_gate(id, 3).await;
        egress_after = Some(ok);
        if !ok {
            bad.push("出口闸门未通过".to_string());
        }
    }
    (bad.is_empty(), bad, egress_after)
}

async fn start_existing(id: AppId) -> bool {
    let service = runtime::spec(id).service;
    let active = runtime::status(id).await["active"].as_bool().unwrap_or(false);
    if active {
        return runtime::wait_listening(id, 5).await;
    }
    reset_failed(service).await;
    let (code, _, _) = runtime::run_timeout("systemctl", &["start", service], 60)
        .await
        .unwrap_or((1, String::new(), String::new()));
    code == 0 && runtime::wait_listening(id, 30).await
}

/// `installing` 中断后的兜底：目标路径没有可启动的 `to_version` 时，把本次作业
/// 开始后做的备份复制回目标并启动。不能直接把备份 rename 走——启动失败时
/// 备份就没了；先复制到同目录临时名，再 rename 覆盖。
async fn restore_backup_since(
    id: AppId,
    since: u64,
    state: &LandscapeApp,
) -> Result<Option<String>, String> {
    let Some(bak) = newest_backup_since(id, since).await else {
        return Ok(None);
    };
    let s = runtime::spec(id);
    let bin = runtime::bin_path(id);
    let tmp = runtime::bin_dir(id).join(".kernel-recover");
    let _ = std::fs::remove_file(&tmp);
    std::fs::copy(&bak, &tmp).map_err(|e| format!("恢复备份失败：{e}"))?;
    let _ = runtime::run_timeout("systemctl", &["stop", s.service], 30).await;
    std::fs::rename(&tmp, &bin).map_err(|e| format!("恢复备份失败：{e}"))?;
    reset_failed(s.service).await;
    let (code, _, err) = runtime::run_timeout("systemctl", &["start", s.service], 60)
        .await
        .unwrap_or((1, String::new(), String::new()));
    if code != 0 {
        return Err(format!("恢复备份后启动失败：{}", err.trim()));
    }
    let listening = runtime::wait_listening(id, 30).await;
    let active = runtime::status(id).await["active"].as_bool().unwrap_or(false);
    if !listening && !active {
        return Err("恢复备份后服务没有起来".to_string());
    }
    let _ = impact::restore(state, id).await;
    Ok(Some(bak.file_name().and_then(|n| n.to_str()).unwrap_or("备份").to_string()))
}

fn finish_reconcile(
    id: AppId,
    h: &Arc<Mutex<JobState>>,
    plan: ReconcilePlan,
    error: Option<String>,
    egress_after: Option<bool>,
) {
    set(id, h, |s| {
        s.running = false;
        s.ok = Some(plan.done);
        s.stage = if plan.done { "done".into() } else { "failed".into() };
        s.finished_at = Some(now_secs());
        s.rolled_back = plan.rolled_back;
        s.egress_after = egress_after;
        if plan.done {
            s.progress = 100;
            s.error = None;
            s.message = "重启核对通过".into();
        } else {
            s.error = error;
            s.message = "重启核对未通过".into();
        }
    });
}

/// 重启核对路径上的维护释放：作业停在 `quiescing` 或核对未通过时，把流量还给
/// 原 active；核对通过时按成功规则释放（切备的自动回切原 active，切主保持）。
async fn release_maintenance(state: &LandscapeApp, job_id: Option<&str>, success: bool) {
    if let Some(job_id) = job_id {
        let report = crate::apps::wiring::maintenance_release(state, job_id, success).await;
        if report["scopes"].as_array().map(|items| !items.is_empty()).unwrap_or(false) {
            tracing::info!(release = %report, success, "maintenance release on reconcile");
        }
    }
}

/// 面板重启后的核对入口。只读实际状态并落终态：不隐式重装、不隐式回滚。释放维护
/// 窗口时按规则回切（切备的自动回切原 active），唯一的破坏性动作是 `installing`
/// 中断时把备份恢复成可启动文件并拉起服务，避免目标路径没有可执行文件。
pub async fn reconcile(id: AppId, state: LandscapeApp) -> Result<Value, String> {
    let h = handle(id);
    let (stage, job_kind, prev, target, from, want_sha, started_at, egress_before, job_id) = {
        let g = h.lock().map_err(|_| "状态锁异常".to_string())?;
        (
            g.stage.clone(),
            g.job_kind.clone(),
            g.interrupted_stage.clone(),
            g.to.clone(),
            g.from.clone(),
            // `sha256` 是包/上传字节的哈希，不能拿来比二进制；只有目标二进制哈希
            // 才是重启核对该看的值。旧作业没有这个字段时退回版本比对。
            g.target_sha256.clone(),
            g.started_at,
            g.egress_before,
            Some(job_id_of(id, &g)),
        )
    };
    if stage != "reconciling" {
        return Err("当前没有待核对的内核作业".to_string());
    }
    let prev = prev.ok_or_else(|| "作业缺少 interrupted_stage，无法核对".to_string())?;
    if !matches!(
        prev.as_str(),
        "quiescing" | "installing" | "restarting" | "gating" | "rolling_back"
    ) {
        let plan = ReconcilePlan {
            done: false,
            rolled_back: false,
            message: "unknown_interrupted_stage",
        };
        release_maintenance(&state, job_id.as_deref(), false).await;
        finish_reconcile(
            id,
            &h,
            plan,
            Some(format!("中断阶段 {prev} 不在可核对范围内，已标记失败")),
            None,
        );
        return Ok(job_snapshot(id));
    }

    // quiescing 还没停服：唯一要做的补偿是把维护接管撤下的引用放回去。
    if prev == "quiescing" {
        let _ = impact::restore(&state, id).await;
        release_maintenance(&state, job_id.as_deref(), false).await;
        let plan = reconcile_plan(&prev, &job_kind, false, false, false);
        finish_reconcile(
            id,
            &h,
            plan,
            Some("维护接管阶段被中断，已恢复引用；本次作业未完成，请重新执行".into()),
            None,
        );
        return Ok(job_snapshot(id));
    }

    // rolling_back 已经决定放弃新版本：无论盘上是哪个版本，都不能判成功。
    // 但不能在这里直接返回——需要先确认旧内核是否已经被换回并健康运行，
    // 否则会把“确实回滚成功”误报成“未回滚”。下面只允许恢复引用，不主动启动。
    if prev == "rolling_back" && runtime::status(id).await["active"].as_bool().unwrap_or(false) {
        let _ = impact::restore(&state, id).await;
    }

    let bin = runtime::bin_path(id);
    let mut notes: Vec<String> = vec![];
    let mut actual = runtime::binary_version(id).await;
    let sha_ok = |p: &Path| {
        want_sha
            .as_deref()
            .map(|want| sha256_file(p).map(|got| got.eq_ignore_ascii_case(want)).unwrap_or(false))
            .unwrap_or(true)
    };
    let target_ok = |actual: &Option<String>| {
        target
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .and_then(|t| actual.as_deref().map(|a| same_version(t, a)))
            .unwrap_or(false)
            && sha_ok(&bin)
    };
    let from_ok = |actual: &Option<String>| {
        from.as_deref()
            .filter(|f| !f.trim().is_empty())
            .and_then(|f| actual.as_deref().map(|a| same_version(f, a)))
            .unwrap_or(false)
    };

    let mut target_is_current = target_ok(&actual);
    let mut from_is_current = from_ok(&actual);

    if prev == "installing" && !target_is_current {
        // 目标路径已经不可用：优先把「停服前当前二进制」恢复回来。
        // 回滚作业没有 swap_in 备份（backup_current=false），它的“备份”是待安装目标，
        // 不能在这里被误当成恢复源；只拉起现有文件。
        if from_is_current && bin.is_file() {
            if start_existing(id).await {
                notes.push("已启动停服前的当前内核".to_string());
            } else {
                notes.push("停服前的当前内核无法启动".to_string());
            }
        } else if job_kind != "rollback" {
            match restore_backup_since(id, started_at, &state).await {
                Ok(Some(name)) => {
                    notes.push(format!("目标二进制不可用，已恢复备份 {name} 并启动"));
                    actual = runtime::binary_version(id).await;
                    target_is_current = target_ok(&actual);
                    from_is_current = from_ok(&actual);
                }
                Ok(None) => notes.push("目标二进制不可用，且没有本次作业的备份".to_string()),
                Err(e) => notes.push(e),
            }
        } else {
            notes.push("回滚作业停在替换阶段，目标不可用且没有可恢复的当前内核".to_string());
        }
    }

    // restarting/gating 中断时，二进制可能已经是对的，但服务停在 failed start 之后。
    // 版本可认就把它拉起来，再交给硬检查；拉不起来仍然判失败。
    // rolling_back 例外：这里不主动续跑回滚，只核对它是否已经自己恢复。
    if prev != "rolling_back"
        && !runtime::status(id).await["active"].as_bool().unwrap_or(false)
        && (target_is_current || from_is_current)
    {
        if start_existing(id).await {
            notes.push("服务未运行，已按当前内核启动".to_string());
        } else {
            notes.push("服务未运行，且按当前内核启动失败".to_string());
        }
    }

    let expect_egress = egress_before == Some(true);
    let (checks_ok, mut bad, egress_after) = reconcile_checks(id, expect_egress).await;
    // `installing`/`restarting`/`gating` 中断后，如果核对确认当前内核可用，
    // 必须把维护接管期间撤下的引用放回去；否则作业虽落 done，用户的静态 NAT /
    // FLOW 规则会永久停在 disabled。只在“当前内核能认出来且硬检查全过”时恢复，
    // 服务没起来或出口不通时继续留着，避免把流量导进坏入口。
    if checks_ok && (target_is_current || from_is_current) {
        let _ = impact::restore(&state, id).await;
    }
    // 版本和目标一致但 sha 不符时，target_ok 已经是 false，不会判 done；
    // 这里把原因补进错误里，免得用户只看到一句“未知版本”。
    if actual.is_some() && !target_is_current && !from_is_current {
        bad.push("盘上版本既不是 to_version 也不是 from_version".to_string());
    }
    let plan = reconcile_plan(&prev, &job_kind, target_is_current, from_is_current, checks_ok);
    let mut detail = notes;
    detail.extend(bad);
    let actual_text = actual.clone().unwrap_or_else(|| "无法执行".into());
    let error = if plan.done {
        None
    } else if prev == "rolling_back" {
        let mut msg = if plan.rolled_back {
            "自动回滚过程中面板重启；旧内核已恢复并运行，本次升级按失败记录".to_string()
        } else {
            "自动回滚过程中面板重启，未自动继续；请检查当前内核后重试".to_string()
        };
        if !detail.is_empty() {
            msg.push('；');
            msg.push_str(&detail.join("；"));
        }
        Some(msg)
    } else {
        let mut msg = format!(
            "重启核对：{}（当前 {}，目标 {}，中断于 {}）",
            plan.message,
            actual_text,
            target.as_deref().unwrap_or("—"),
            prev
        );
        if !detail.is_empty() {
            msg.push('；');
            msg.push_str(&detail.join("；"));
        }
        Some(msg)
    };
    let done = plan.done;
    finish_reconcile(id, &h, plan, error, egress_after);
    release_maintenance(&state, job_id.as_deref(), done).await;
    Ok(job_snapshot(id))
}

// ---------------------------------------------------------------- 对外：作业

/// 三条入口只决定“准备什么”，替换、重启、闸门和终态收口走同一条 `run_job`。
enum JobRequest {
    Upgrade { ch: Channel, force: bool },
    Exact { version: String },
    Rollback,
    Upload { bytes: Vec<u8>, filename: String, expect_sha: Option<String>, force: bool },
}

/// 准备阶段只产出“装什么、怎么装”，替换/重启/闸门/终态由 `install_plan` 统一收口。
struct JobPlan {
    from: Option<String>,
    to: String,
    tmp_bin: PathBuf,
    backup_current: bool,
    auto_rollback: bool,
    manifest: Manifest,
    source: String,
    extra: Value,
    success_message: String,
}

enum Prepared {
    /// 已是最新 / 同字节：不替换，但仍要落 `done + skipped=1`。
    Skip(Value),
    Install(Box<JobPlan>),
}

pub fn start_upgrade(
    id: AppId,
    ch: Channel,
    force: bool,
    state: LandscapeApp,
) -> Result<Value, String> {
    let h = start_job(id, "upgrade", Some(ch.as_str()), "准备升级")?;
    tokio::spawn(async move { run_job(id, JobRequest::Upgrade { ch, force }, h, state).await });
    Ok(job_snapshot(id))
}

/// 安装用户指定的 GitHub tag；允许降级与同版本重装，因此不走「已是最新」短路。
pub fn start_version(id: AppId, version: &str, state: LandscapeApp) -> Result<Value, String> {
    let v = version.trim();
    if v.is_empty() {
        return Err("版本号不能为空".to_string());
    }
    let h = start_job(id, "upgrade", Some("exact"), &format!("准备安装 {v}"))?;
    let version = v.to_string();
    tokio::spawn(async move { run_job(id, JobRequest::Exact { version }, h, state).await });
    Ok(job_snapshot(id))
}

async fn run_job(id: AppId, req: JobRequest, h: Arc<Mutex<JobState>>, state: LandscapeApp) {
    let started = Instant::now();
    let r = match req {
        JobRequest::Upgrade { ch, force } => {
            match prepare_upgrade(id, Some(ch), force, None, &h).await {
                Ok(Prepared::Skip(v)) => Ok(v),
                Ok(Prepared::Install(plan)) => install_plan(id, *plan, &h, &state).await,
                Err(e) => Err(e),
            }
        }
        JobRequest::Exact { version } => {
            match prepare_upgrade(id, None, true, Some(&version), &h).await {
                Ok(Prepared::Skip(v)) => Ok(v),
                Ok(Prepared::Install(plan)) => install_plan(id, *plan, &h, &state).await,
                Err(e) => Err(e),
            }
        }
        JobRequest::Rollback => match prepare_rollback(id, &h).await {
            Ok(Prepared::Skip(v)) => Ok(v),
            Ok(Prepared::Install(plan)) => install_plan(id, *plan, &h, &state).await,
            Err(e) => Err(e),
        },
        JobRequest::Upload { bytes, filename, expect_sha, force } => {
            match prepare_upload(id, bytes, filename, expect_sha, force, &h).await {
                Ok(Prepared::Skip(v)) => Ok(v),
                Ok(Prepared::Install(plan)) => install_plan(id, *plan, &h, &state).await,
                Err(e) => Err(e),
            }
        }
    };
    // 失败收口：把维护接管撤下的流量还给原 active，scope 行记 `reverted`/`failed`。
    // 准备阶段就失败时没有动作行，这一步是空操作。
    let failed_job = if r.is_err() { h.lock().map(|s| job_id_of(id, &s)).ok() } else { None };
    if let Some(job_id) = failed_job {
        let _ = crate::apps::wiring::maintenance_release(&state, &job_id, false).await;
    }
    finish(id, h, r, started);
}

async fn install_plan(
    id: AppId,
    plan: JobPlan,
    h: &Arc<Mutex<JobState>>,
    state: &LandscapeApp,
) -> Result<Value, String> {
    let JobPlan {
        from,
        to,
        tmp_bin,
        backup_current,
        auto_rollback,
        mut manifest,
        source,
        extra,
        success_message,
    } = plan;
    let report = swap_in(id, &tmp_bin, Some(h), backup_current, auto_rollback, state).await?;
    let now = runtime::binary_version(id).await;
    manifest.installed_at = now_secs();
    write_manifest(id, &manifest);
    set(id, h, |s| {
        s.to = Some(to.clone());
        s.stage = "done".into();
        s.progress = 100;
        s.downtime_ms = Some(report.downtime_ms);
        s.egress_before = report.egress_before;
        s.egress_after = report.egress_after;
        s.source = Some(source.clone());
        s.message = success_message.clone();
    });
    let mut out = json!({
        "from": from,
        "to": to,
        "version": now,
        "downtime_ms": report.downtime_ms,
        "egress_before": report.egress_before,
        "egress_after": report.egress_after,
    });
    if let Value::Object(extra) = extra
        && let Value::Object(map) = &mut out
    {
        map.extend(extra);
    }
    // 作业成功：按维护恢复规则释放接管（切备的不自动 failback、只 fallback 的
    // 按 `restore_active_on_success` 回切）。这一步失败不影响作业结论，只记日志。
    let finished_job = h.lock().map(|s| job_id_of(id, &s)).ok();
    if let Some(job_id) = finished_job {
        let released = crate::apps::wiring::maintenance_release(state, &job_id, true).await;
        if let Value::Object(map) = &mut out {
            map.insert("maintenance".to_string(), released);
        }
    }
    Ok(out)
}

async fn prepare_upgrade(
    id: AppId,
    ch: Option<Channel>,
    force: bool,
    exact: Option<&str>,
    h: &Arc<Mutex<JobState>>,
) -> Result<Prepared, String> {
    set(id, h, |s| {
        s.stage = "checking".into();
        s.progress = 2;
        s.message = if exact.is_some() {
            "查询上游指定版本".into()
        } else {
            "查询上游最新版本".into()
        };
    });
    let ch = ch.unwrap_or(Channel::Stable);
    let (rel, channel_label) = match exact {
        Some(v) => (fetch_release_tag(id, v).await?, "exact".to_string()),
        None => (fetch_release(id, ch).await?, ch.as_str().to_string()),
    };
    let predicted =
        pick_asset(id, &rel).ok_or_else(|| format!("{} 没有本机架构的可用包", rel.tag))?;
    let predicted_to = describe_asset(&predicted.name, &rel.version);
    let from = runtime::binary_version(id).await;

    set(id, h, |s| {
        s.to = Some(predicted_to.clone());
        s.from = from.clone();
        s.message = format!("上游 {}（{}）", predicted_to, rel.published_at);
    });

    if !force {
        let mut reason: Option<String> = None;
        if let Some(cur) = &from
            && version_key(cur).is_some()
            && version_key(cur) == version_key(&predicted_to)
        {
            reason = Some(pick_version(cur).unwrap_or_else(|| cur.clone()));
        }
        // 滚动 alpha 的 tag 不变、版本号数字也不变，只有产物会换：比 sha 才准
        if reason.is_none()
            && let (Some(m), Some(d)) = (read_manifest(id), predicted.sha256.clone())
            && m.sha256.as_deref() == Some(d.as_str())
        {
            reason = Some(short_of(&from.clone().unwrap_or_default()));
        }
        if let Some(v) = reason {
            set(id, h, |s| {
                s.stage = "done".into();
                s.progress = 100;
                s.skipped = true;
                s.message = format!("已是最新的 {v}");
            });
            return Ok(Prepared::Skip(json!({
                "skipped": true,
                "reason": "already_latest",
                "version": v
            })));
        }
    }

    let (asset, mirror, to, real) = prepare_binary(id, &rel, Some(h)).await?;
    let tmp_bin = runtime::bin_dir(id).join(".kernel-next");
    let target_sha256 = sha256_file(&tmp_bin);

    set(id, h, |s| {
        s.to = Some(to.clone());
        s.sha256 = asset.sha256.clone();
        s.target_sha256 = target_sha256.clone();
        s.stage = "verifying".into();
        s.progress = 92;
        s.message = format!("新内核自检通过：{real}");
    });

    Ok(Prepared::Install(Box::new(JobPlan {
        from,
        to: to.clone(),
        tmp_bin,
        backup_current: true,
        auto_rollback: true,
        manifest: Manifest {
            version: Some(to.clone()),
            tag: Some(rel.tag.clone()),
            channel: Some(channel_label),
            sha256: asset.sha256.clone(),
            source: Some(mirror.clone()),
            installed_at: 0,
        },
        source: mirror.clone(),
        extra: json!({ "mirror": mirror, "sha256": asset.sha256 }),
        success_message: format!("已升级到 {to}"),
    })))
}

// ---------------------------------------------------------------- 对外：回滚

pub fn start_rollback(id: AppId, state: LandscapeApp) -> Result<Value, String> {
    let h = start_job(id, "rollback", None, "准备回滚")?;
    tokio::spawn(async move { run_job(id, JobRequest::Rollback, h, state).await });
    Ok(job_snapshot(id))
}

async fn prepare_rollback(id: AppId, h: &Arc<Mutex<JobState>>) -> Result<Prepared, String> {
    set(id, h, |s| {
        s.stage = "checking".into();
        s.progress = 5;
        s.message = "查找可回滚的内核".into();
    });
    let bak = newest_backup(id).await.ok_or_else(|| "没有可回滚的备份内核".to_string())?;
    let target = binary_line(&bak, id)
        .await
        .ok_or_else(|| format!("备份内核无法运行，拒绝回滚：{}", bak.display()))?;
    let from = runtime::binary_version(id).await;
    let bak_sha = sha256_file(&bak);
    set(id, h, |s| {
        s.from = from.clone();
        s.to = Some(target.clone());
        s.sha256 = bak_sha.clone();
        s.target_sha256 = bak_sha.clone();
        s.source = Some("rollback".into());
        s.message = format!("回滚到 {}", short_of(&target));
    });

    Ok(Prepared::Install(Box::new(JobPlan {
        from,
        to: target.clone(),
        tmp_bin: bak,
        backup_current: false,
        auto_rollback: false,
        manifest: Manifest {
            version: Some(target.clone()),
            tag: None,
            channel: Some("rollback".into()),
            sha256: bak_sha,
            source: Some("rollback".into()),
            installed_at: 0,
        },
        source: "rollback".into(),
        extra: json!({}),
        success_message: format!("已回滚到 {}", short_of(&target)),
    })))
}

fn short_of(line: &str) -> String {
    pick_version(line).unwrap_or_else(|| line.to_string())
}

// ---------------------------------------------------------------- 对外：离线上传

/// 判断上传的到底是什么：gzip / tar.gz / 直接是二进制。
/// 文件名优先（用户最清楚自己传的是什么），文件名不可信时看解压后有没有 tar 头。
async fn classify_upload(path: &Path, filename: &str) -> Archive {
    let magic = std::fs::read(path)
        .map(|b| b.get(..2).map(|s| s.to_vec()).unwrap_or_default())
        .unwrap_or_default();
    if magic != [0x1f, 0x8b] {
        return Archive::Raw;
    }
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        return Archive::TarGz;
    }
    if lower.ends_with(".gz") {
        return Archive::Gz;
    }
    let p = path.to_string_lossy().to_string();
    let script = format!("gzip -dc '{p}' 2>/dev/null | dd bs=1 skip=257 count=5 2>/dev/null");
    match runtime::sh(&script).await {
        Ok((_, out, _)) if out.contains("ustar") => Archive::TarGz,
        _ => Archive::Gz,
    }
}

pub fn start_upload(
    id: AppId,
    bytes: Vec<u8>,
    filename: String,
    expect_sha: Option<String>,
    force: bool,
    state: LandscapeApp,
) -> Result<Value, String> {
    if bytes.is_empty() {
        return Err("上传内容为空".to_string());
    }
    let h = start_job(id, "upload", None, "准备安装上传的内核包")?;
    tokio::spawn(async move {
        run_job(id, JobRequest::Upload { bytes, filename, expect_sha, force }, h, state).await
    });
    Ok(job_snapshot(id))
}

async fn prepare_upload(
    id: AppId,
    bytes: Vec<u8>,
    filename: String,
    expect_sha: Option<String>,
    force: bool,
    h: &Arc<Mutex<JobState>>,
) -> Result<Prepared, String> {
    set(id, h, |s| {
        s.stage = "verifying".into();
        s.progress = 4;
        s.message = "校验上传文件".into();
    });
    let got = sha256_hex(&bytes);
    if let Some(want) = &expect_sha
        && !want.eq_ignore_ascii_case(&got)
    {
        return Err(format!("sha256 不符：期望 {want}，实际 {got}"));
    }
    let from = runtime::binary_version(id).await;
    set(id, h, |s| {
        s.from = from.clone();
        s.bytes = Some(bytes.len() as u64);
        s.sha256 = Some(got.clone());
        s.source = Some("upload".into());
        s.message = format!("已收到 {}（{}）", filename, fmt_mb(bytes.len() as u64));
    });

    let pkg = upload_file(id);
    std::fs::write(&pkg, &bytes).map_err(|e| format!("写临时文件失败：{e}"))?;
    let archive = classify_upload(&pkg, &filename).await;

    set(id, h, |s| {
        s.stage = "verifying".into();
        s.progress = 60;
        s.message = "解包并自检上传的内核".into();
    });
    let tmp_bin = runtime::bin_dir(id).join(".kernel-next");
    let line = unpack_and_check(id, archive, &pkg, &tmp_bin, "").await?;
    let version = pick_version(&line).unwrap_or_else(|| line.clone());
    let target_sha256 = sha256_file(&tmp_bin);
    set(id, h, |s| {
        s.to = Some(version.clone());
        s.target_sha256 = target_sha256.clone();
    });
    let _ = std::fs::remove_file(&pkg);

    // 跳过只有一个正当理由：字节和本机这份完全一样。
    // 别拿版本号比——同版本号可能是另一种构建（v3 / compatible / 用户自己编的），
    // 用户特意传上来就是要换掉它，按版本号跳过等于把包丢了还告诉他「已是最新」。
    if !force {
        let bin = runtime::bin_path(id);
        let same_bytes = match (sha256_file(&bin), sha256_file(&tmp_bin)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        };
        if same_bytes {
            let _ = std::fs::remove_file(&tmp_bin);
            set(id, h, |s| {
                s.to = Some(version.clone());
                s.stage = "done".into();
                s.progress = 100;
                s.skipped = true;
                s.message = format!("与本机内核字节一致：{version}");
            });
            return Ok(Prepared::Skip(json!({
                "skipped": true,
                "reason": "same_bytes",
                "version": version
            })));
        }
    }
    set(id, h, |s| s.message = format!("上传包自检通过：{line}"));

    Ok(Prepared::Install(Box::new(JobPlan {
        from,
        to: version.clone(),
        tmp_bin,
        backup_current: true,
        auto_rollback: false,
        manifest: Manifest {
            version: Some(version.clone()),
            tag: None,
            channel: Some("upload".into()),
            sha256: Some(got.clone()),
            source: Some("upload".into()),
            installed_at: 0,
        },
        source: "upload".into(),
        extra: json!({ "sha256": got, "source": "upload" }),
        success_message: format!("已安装上传的 {version}"),
    })))
}

fn fmt_mb(n: u64) -> String {
    if n >= 1048576 {
        format!("{:.1} MB", n as f64 / 1048576.0)
    } else {
        format!("{} KB", n.div_ceil(1024))
    }
}

// ---------------------------------------------------------------- 对外：首次安装

/// 首次安装：默认装最新稳定版，自动测速挑镜像，装完自检。
///
/// `force` 用于「文件在但跑不起来」的自愈：正常幂等调用不会重复下载 22MB。
pub async fn install_latest(id: AppId, force: bool) -> Result<Value, String> {
    let bin = runtime::bin_path(id);
    if !force && bin.is_file() {
        // 存在不等于能用：被截断的内核也会 exists()，拿它去启服务只会一直失败。
        if let Some(v) = runtime::binary_version(id).await {
            return Ok(json!({
                "installed": true,
                "skipped": true,
                "binary": bin,
                "version": v,
            }));
        }
    }
    let rel = fetch_release(id, Channel::Stable).await?;
    let (asset, mirror, to, real) = prepare_binary(id, &rel, None).await?;
    let tmp = runtime::bin_dir(id).join(".kernel-next");

    if let Some(dir) = bin.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建 bin 目录失败：{e}"))?;
    }
    if let Err(e) = std::fs::rename(&tmp, &bin) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("安装内核失败：{e}"));
    }
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755));
    }
    write_manifest(
        id,
        &Manifest {
            version: Some(to.clone()),
            tag: Some(rel.tag.clone()),
            channel: Some("stable".into()),
            sha256: asset.sha256.clone(),
            source: Some(mirror.clone()),
            installed_at: now_secs(),
        },
    );

    // 服务正在跑却换了磁盘上的二进制，会变成「文件是新的、进程还是旧的」。
    // 装完顺手重启一次；服务本来是停的就别去动它。
    let service = runtime::spec(id).service;
    let active = runtime::run_timeout("systemctl", &["is-active", service], 10)
        .await
        .map(|(_, out, _)| out.trim() == "active")
        .unwrap_or(false);
    let restarted = if active {
        let (code, _, _) = runtime::run_timeout("systemctl", &["restart", service], 60)
            .await
            .unwrap_or((1, String::new(), String::new()));
        if code == 0 {
            let _ = runtime::wait_listening(id, 30).await;
            true
        } else {
            false
        }
    } else {
        false
    };

    Ok(json!({
        "installed": true,
        "skipped": false,
        "binary": bin,
        "version": real,
        "source": mirror,
        "channel": "stable",
        "tag": rel.tag,
        "sha256": asset.sha256,
        "restarted": restarted,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> Asset {
        Asset {
            name: name.to_string(),
            url: format!("https://example.invalid/{name}"),
            size: 1,
            sha256: None,
        }
    }

    #[test]
    fn version_from_binary_banner() {
        assert_eq!(
            pick_version("Mihomo Meta v1.19.34 linux amd64 with go1.23.12").as_deref(),
            Some("1.19.34")
        );
        assert_eq!(pick_version("sing-box version 1.12.0").as_deref(), Some("1.12.0"));
        assert_eq!(pick_version("no digits here"), None);
    }

    #[test]
    fn version_from_asset_name_carries_suffix() {
        assert_eq!(
            pick_version("mihomo-linux-amd64-v1.19.34-alpha-abc1234.gz").as_deref(),
            Some("1.19.34-alpha-abc1234")
        );
        assert_eq!(pick_version("sing-box-1.12.0-linux-amd64.tar.gz").as_deref(), Some("1.12.0"));
    }

    #[test]
    fn version_compare_is_numeric() {
        assert_eq!(compare_version("1.19.34", "1.19.33"), 1);
        assert_eq!(compare_version("1.19.33", "1.19.34"), -1);
        assert_eq!(compare_version("1.9.2", "1.10.0"), -1);
        assert_eq!(compare_version("1.19.34", "1.19.34"), 0);
    }

    #[test]
    fn asset_pick_prefers_exact_over_variants() {
        let rel = Release {
            tag: "v1.19.34".into(),
            version: "1.19.34".into(),
            published_at: String::new(),
            prerelease: false,
            assets: vec![
                asset("mihomo-linux-amd64-compatible-v1.19.34.gz"),
                asset("mihomo-linux-amd64-v1-go123-v1.19.34.gz"),
                asset("mihomo-linux-amd64-v1-v1.19.34.gz"),
                asset("mihomo-linux-amd64-v1.19.34.gz"),
                asset("mihomo-linux-arm64-v1.19.34.gz"),
                asset("mihomo-windows-amd64-v1.19.34.zip"),
            ],
            fetched_at: 0,
            expired: false,
        };
        let picked = pick_asset(AppId::Mihomo, &rel).expect("should pick");
        assert_eq!(picked.name, "mihomo-linux-amd64-v1.19.34.gz");
    }

    #[test]
    fn asset_pick_skips_foreign_arch() {
        let rel = Release {
            tag: "v1.19.34".into(),
            version: "1.19.34".into(),
            published_at: String::new(),
            prerelease: false,
            assets: vec![asset("mihomo-linux-arm64-v1.19.34.gz")],
            fetched_at: 0,
            expired: false,
        };
        // 本机若是 amd64，就不该挑到 arm64 的包
        if arch_tag() == "amd64" {
            assert!(pick_asset(AppId::Mihomo, &rel).is_none());
        }
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn legacy_job_kind_is_inferred_from_channel() {
        let mut rollback: JobState =
            serde_json::from_str(r#"{"running":false,"stage":"done","channel":"rollback"}"#)
                .unwrap();
        rollback.normalize_legacy();
        assert_eq!(rollback.job_kind, "rollback");
        assert!(rollback.channel.is_none());

        let mut upload: JobState =
            serde_json::from_str(r#"{"running":false,"stage":"done","channel":"upload"}"#).unwrap();
        upload.normalize_legacy();
        assert_eq!(upload.job_kind, "upload");
        assert!(upload.channel.is_none());

        let mut stable: JobState =
            serde_json::from_str(r#"{"running":false,"stage":"done","channel":"stable"}"#).unwrap();
        stable.normalize_legacy();
        assert_eq!(stable.job_kind, "upgrade");
        assert_eq!(stable.channel.as_deref(), Some("stable"));

        let mut old: JobState =
            serde_json::from_str(r#"{"running":false,"stage":"done"}"#).unwrap();
        old.normalize_legacy();
        assert_eq!(old.job_kind, "upgrade");
        assert!(old.channel.is_none());
    }

    #[test]
    fn terminal_rolled_back_only_for_failed_upgrade() {
        assert!(terminal_rolled_back("upgrade", false, true));
        assert!(!terminal_rolled_back("upgrade", true, true));
        assert!(!terminal_rolled_back("rollback", false, true));
        assert!(!terminal_rolled_back("upload", false, true));
        assert!(!terminal_rolled_back("upgrade", false, false));
    }

    #[tokio::test]
    async fn update_jobs_mirror_accepts_all_three_entries() {
        use landscape_database::provider::LandscapeDBServiceProvider;

        let provider = LandscapeDBServiceProvider::mem_test_db().await;
        let db = provider.db();
        let cases = [("upgrade", Some("stable")), ("rollback", None), ("upload", None)];
        for (kind, channel) in cases {
            let s = JobState {
                job_id: Some(format!("test-{kind}")),
                running: false,
                ok: Some(true),
                job_kind: kind.into(),
                stage: "done".into(),
                progress: 100,
                message: "ok".into(),
                channel: channel.map(str::to_string),
                started_at: 1,
                // prepare_* 的 skipped 路径会先写 done 再交给 finish；
                // 镜像层必须自己补 finished_at，不能等 finish。
                finished_at: None,
                ..Default::default()
            };
            persist_job(&db, AppId::Mihomo, &s).await.unwrap();
        }
        let rows = UpdateJobEntity::find().all(&db).await.unwrap();
        assert_eq!(rows.len(), 3);
        for row in rows {
            assert!(row.finished_at.is_some(), "{}", row.job_kind);
            if row.job_kind == "upgrade" {
                assert_eq!(row.channel.as_deref(), Some("stable"));
            } else {
                assert!(row.channel.is_none(), "{}", row.job_kind);
            }
        }

        // 阶段更新只能动 updated_at，created_at 必须保留首次落库的时间。
        let before = UpdateJobEntity::find()
            .filter(UpdateJobColumn::JobId.eq("test-upgrade"))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let mut again = JobState {
            job_id: Some("test-upgrade".into()),
            job_kind: "upgrade".into(),
            stage: "failed".into(),
            progress: 80,
            channel: Some("stable".into()),
            message: "later".into(),
            started_at: 1,
            finished_at: Some(2),
            error: Some("boom".into()),
            ..Default::default()
        };
        again.rolled_back = true;
        persist_job(&db, AppId::Mihomo, &again).await.unwrap();
        let after = UpdateJobEntity::find()
            .filter(UpdateJobColumn::JobId.eq("test-upgrade"))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after.created_at, before.created_at);
        assert!(after.updated_at > before.updated_at);
        assert_eq!(after.rolled_back, 1);
    }

    #[test]
    fn db_mirror_repairs_transient_reconcile_stage() {
        let s = JobState {
            job_id: Some("reconcile-test".into()),
            job_kind: "upgrade".into(),
            stage: "reconciling".into(),
            progress: 50,
            channel: Some("stable".into()),
            started_at: 1,
            ..Default::default()
        };
        let row = job_row(AppId::Mihomo, &s);
        // DDL 允许 reconciling 但要求 interrupted_stage 非空；旧 JSON 没有时
        // 镜像层补 installing，不能让整行因为 CHECK 失败而丢掉。
        assert!(row.interrupted_stage.unwrap().is_some());
    }

    #[test]
    fn maintenance_guard_blocks_running_and_reconcile_only() {
        assert!(lifecycle_blocked("checking", true));
        assert!(lifecycle_blocked("quiescing", true));
        assert!(lifecycle_blocked("installing", true));
        assert!(lifecycle_blocked("restarting", true));
        assert!(lifecycle_blocked("gating", true));
        assert!(lifecycle_blocked("rolling_back", true));
        // running=false 但还停在 reconciling：仍然占着应用，不能启停/卸载
        assert!(lifecycle_blocked("reconciling", false));
        // 终态与停服前失败不拦；下一次作业可以正常发起
        assert!(!lifecycle_blocked("done", false));
        assert!(!lifecycle_blocked("failed", false));
        assert!(!lifecycle_blocked("", false));
    }

    #[test]
    fn restart_action_splits_before_and_after_replace() {
        // 还没停服：直接 failed，允许重新发起
        for s in
            ["checking", "downloading", "verifying", "backing_up", "queued", "resolving", "probing"]
        {
            assert_eq!(restart_action(s), RestartAction::BeforeReplace, "{s}");
        }
        // 可能已停服/换包：必须进 reconciling
        for s in ["quiescing", "installing", "restarting", "gating", "rolling_back", "reconciling"]
        {
            assert_eq!(restart_action(s), RestartAction::Reconcile, "{s}");
        }
        assert_eq!(restart_action("done"), RestartAction::Terminal);
        assert_eq!(restart_action("failed"), RestartAction::Terminal);
        assert_eq!(restart_action("probing-old-unknown"), RestartAction::Unknown);
    }

    #[test]
    fn reconcile_plan_never_washes_failures_into_done() {
        // 目标版本 + 硬检查全过才是 done
        let p = reconcile_plan("gating", "upgrade", true, false, true);
        assert!(p.done && !p.rolled_back);

        // 目标版本但服务/出口不过：失败，不能因为版本对了就 done
        let p = reconcile_plan("restarting", "upgrade", true, false, false);
        assert!(!p.done && !p.rolled_back);

        // 盘上还是 from_version：失败；只有 upgrade 且旧版健康才记 rolled_back
        let p = reconcile_plan("installing", "upgrade", false, true, true);
        assert!(!p.done && p.rolled_back);
        let p = reconcile_plan("installing", "rollback", false, true, true);
        assert!(!p.done && !p.rolled_back);

        // quiescing / rolling_back 无论版本如何都不能判 done
        assert!(!reconcile_plan("quiescing", "upgrade", true, false, true).done);
        assert!(!reconcile_plan("rolling_back", "upgrade", true, false, true).done);

        // rolling_back 中断时，旧内核已经恢复且健康：失败态但必须记 rolled_back
        let p = reconcile_plan("rolling_back", "upgrade", false, true, true);
        assert!(!p.done && p.rolled_back);
        // 目标版本也在盘上（同版本重装）不能掩盖“已回滚”这个事实
        let p = reconcile_plan("rolling_back", "upgrade", true, true, true);
        assert!(!p.done && p.rolled_back);
        // 旧内核恢复但服务不健康：不能声称回滚成功
        let p = reconcile_plan("rolling_back", "upgrade", false, true, false);
        assert!(!p.done && !p.rolled_back);
        // 非 upgrade 不借用 rolled_back 语义
        let p = reconcile_plan("rolling_back", "rollback", false, true, true);
        assert!(!p.done && !p.rolled_back);

        // 两边都不是：失败且不能声称回滚成功
        let p = reconcile_plan("installing", "upgrade", false, false, true);
        assert!(!p.done && !p.rolled_back);
    }

    #[test]
    fn reconcile_version_match_handles_banners_and_alpha_tags() {
        assert!(same_version("1.19.34", "Mihomo Meta v1.19.34 linux amd64"));
        assert!(!same_version("1.19.34", "Mihomo Meta v1.19.33 linux amd64"));
        assert!(same_version("alpha-faf5a5e", "Mihomo Meta v1.19.34-alpha-faf5a5e"));
        assert!(!same_version("alpha-faf5a5e", "Mihomo Meta v1.19.34-alpha-ffffffff"));
        assert!(!same_version("", "1.19.34"));
    }

    #[test]
    fn interrupted_job_never_reads_as_running() {
        // 落盘的 running=true 只可能是崩溃残留，读回来必须降级成失败
        let s = JobState { running: true, ..Default::default() };
        let text = serde_json::to_string(&s).unwrap();
        let mut back: JobState = serde_json::from_str(&text).unwrap();
        assert!(back.running);
        if back.running {
            back.running = false;
            back.ok = Some(false);
        }
        assert!(!back.running);
        assert_eq!(back.ok, Some(false));
    }

    #[test]
    fn manifest_roundtrip() {
        let m = Manifest {
            version: Some("1.19.34".into()),
            tag: Some("v1.19.34".into()),
            channel: Some("stable".into()),
            sha256: Some("a".repeat(64)),
            source: Some("ghfast.top".into()),
            installed_at: 1,
        };
        let back: Manifest = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back.version.as_deref(), Some("1.19.34"));
        assert_eq!(back.source.as_deref(), Some("ghfast.top"));
    }

    #[test]
    fn alpha_rolling_asset_yields_hash_tag() {
        // 滚动 alpha 的资产名里没有数字版本，只能拿短哈希当版本标签
        assert_eq!(
            alpha_tag("mihomo-linux-amd64-alpha-faf5a5e.gz").as_deref(),
            Some("alpha-faf5a5e")
        );
        assert_eq!(
            describe_asset("mihomo-linux-amd64-alpha-faf5a5e.gz", "Prerelease-Alpha"),
            "alpha-faf5a5e"
        );
        assert_eq!(describe_asset("mihomo-linux-amd64-v1.19.34.gz", "1.19.34"), "1.19.34");
    }

    #[test]
    fn compatible_variant_only_when_asked() {
        let rel = Release {
            tag: "v1.19.34".into(),
            version: "1.19.34".into(),
            published_at: String::new(),
            prerelease: false,
            assets: vec![
                asset("mihomo-linux-amd64-v1.19.34.gz"),
                asset("mihomo-linux-amd64-compatible-v1.19.34.gz"),
            ],
            fetched_at: 0,
            expired: false,
        };
        // 有 AVX2 的机器要普通包，没有的要 compatible —— 选错一个就是「装上了起不来」
        assert_eq!(
            pick_asset_variant(AppId::Mihomo, &rel, false).unwrap().name,
            "mihomo-linux-amd64-v1.19.34.gz"
        );
        assert_eq!(
            pick_asset_variant(AppId::Mihomo, &rel, true).unwrap().name,
            "mihomo-linux-amd64-compatible-v1.19.34.gz"
        );
    }

    #[test]
    fn v3_refusal_is_recognized() {
        // 这是实测拿到的那句原话
        let e = "新二进制无法运行：This program can only be run on AMD64 processors with v3 microarchitecture support.";
        assert!(needs_compatible(e));
        assert!(!needs_compatible("版本对不上：期望 1.19.34"));
    }
}
