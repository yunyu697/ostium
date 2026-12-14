# 版本号规则

适用于本仓库的代码版本、Git tag 与发布产物。

## 格式

`vMAJOR.MINOR.PATCH`

- Git tag 带 `v` 前缀，例如 `v26.0.0`。
- 代码与包清单不带 `v`：`Cargo.toml`、`landscape-webui/package.json`、`landscape-types/package.json` 均写 `26.0.0`。

## 进位规则

- **MAJOR = 发布年份后两位**。2026 年发布用 `26`，2027 年用 `27`。跨年时 MAJOR 进位，MINOR 与 PATCH 归零。
- **MINOR = 大更新**。功能批次、架构调整、交互或数据模型有较大变化时进位。
- **PATCH = 小更新**。缺陷修复、文案与样式微调、不改变既有行为的小改动时进位。

示例：

| 变更 | 版本 |
| --- | --- |
| 2026 年新版本基线 | `26.0.0` |
| 修一个界面缺陷 | `26.0.1` |
| 一批新功能或较大改版 | `26.1.0` |
| 2027 年首个版本 | `27.0.0` |

## 发布动作

1. 改 `Cargo.toml` 的 `workspace.package.version`，同步 `landscape-webui/package.json`、`landscape-types/package.json`，并更新 `Cargo.lock` 根包版本。
2. 在 `CHANGELOG.md` 顶部写本次版本条目。
3. 提交版本改动。
4. 打 annotated tag：`git tag -a v26.0.0 -m "v26.0.0"`。
5. 推送提交与 tag。推送 tag 会触发 `.github/workflows/build-and-release.yml` 构建发布产物。
