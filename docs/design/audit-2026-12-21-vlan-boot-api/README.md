# 26.8.11 真机验证：VLAN 与 boot 三个接口

验证目标：26.8.11 把 `api/network.ts` 的 VLAN 增删与 boot 开关三处从「直返响应体」改成 `unwrap_body(await …)` 后，是否与后端真实返回形状一致，以及这三个接口在真机上的实际副作用。

- 被测机：220（`10.0.0.220`，26.8.11 / `git=986625e01`）
- 时间：2026-12-21 19:0x
- 脚本：本目录 `verify-vlan.sh`（VLAN 建删 + boot 翻转）、`verify-boot.sh`（boot 专项）、`iflist.py`（解析 `/api/v1/interfaces/all`）

## 一、后端返回形状

三处接口都走 `LandscapeApiResp::success(())`，实测响应体：

```
POST /api/v1/interfaces/vlan            -> 200  {"data":null}
DELETE /api/v1/interfaces/vlan/{name}   -> 200  {"data":null}
POST /api/v1/interfaces/{iface}/boot/{status} -> 200  {"data":null}
```

信封里只有 `data: null`，没有 `code/message` 之外的业务字段。前端三处调用点都是 `await` 后丢弃返回值，`unwrap_body` 返回 `null` 与改造前「拿到整个信封对象」在行为上等价 —— 改造正确，且这正好是「有 `data` 键就取 `data`」规则在 `null` 上的边界用例。

> 注：`/api/v1/interfaces` 根路径没有 GET（`api.route_not_found`），列表在 `/api/v1/interfaces/all`，结构是 `{data:{managed:[{config:{…},status,…,wifi_info}],unmanaged:[…]}}` — `enable_in_boot`、`zone_type` 都在 `managed[].config` 里。

## 二、VLAN 建删（父接口 `br-lan`，临时 VLAN 4001）

| 步骤 | 结果 |
|---|---|
| `POST /vlan` `{"name":"br-lan.4001","parent":"br-lan","vlan_id":4001,"zone_type":"lan","enable_in_boot":false}` | HTTP 200 `{"data":null}` |
| 接口表读回 | `br-lan.4001\|lan\|False\|br-lan` — zone 与 boot 都按请求落库 |
| 内核 | `br-lan.4001@br-lan` 已建立（`<BROADCAST,MULTICAST>`） |
| `DELETE /vlan/br-lan.4001` | HTTP 200，接口表与内核均消失 |
| 再删一次同名 | HTTP 200（幂等，`delete_vlan` 对不存在对象直接返回 Ok） |
| 收尾 | 接口集合与开始时逐行一致（3 个被管接口），`br-lan` 地址 `192.168.5.1/24`、默认路由 `via 10.0.0.1 dev ens18` 未变 |

## 三、boot 开关（`br-lan`）

| 步骤 | 结果 |
|---|---|
| `POST /boot/false` | HTTP 200，接口表读回 `False` |
| `POST /boot/true`（复位） | HTTP 200，接口表读回 `True`，与开始一致 |

## 四、发现的两个问题（均非 26.8.11 引入）

1. **写接口对不存在的对象回 200**：`POST /api/v1/interfaces/NoSuchIface0/boot/false` 返回 `200 {"data":null}`，`GET /api/v1/interfaces//boot/true`（空名字）同样 200。根因在 `iface_service.rs::change_dev_boot_status`：查不到配置、也查不到物理设备时 `return;`，上层包装成 `success(())`。前端无法区分「设置成功」与「什么也没做」，用户点了开关会看到「成功」但值不变。
2. **bool 路径参数只认小写**：`POST /boot/True` 回 `400 Invalid URL: Cannot parse value at index 1 with value "True" to a bool` —— 框架原始报错直接透给客户端，没有领域错误码。目前前端只发小写，但契约上仍是漏的。

建议在 26.8.12 一起修：`change_dev_boot_status` 返回 `Result`，未知接口回 `404 iface.not_found`；bool 解析失败包成 `400 iface.invalid_boot_status`，二者补单测。

## 五、修复结果（26.8.12）

两条都按上面的方向修了，错误码与当初的建议差一个：bool 解析失败最终没单独开 `iface.invalid_boot_status`，而是走通用的路径参数错误 `request.invalid_path`（`ApiPath<T>` 提取器统一处理 `/status/{bool}`、`/boot/{bool}`、`/wifi_mode/{WifiMode}` 三处，不为单个接口造枚举）。

| 请求 | 26.8.11 | 26.8.12 |
|---|---|---|
| `POST /interfaces/NoSuchIface0/boot/false` | `200 {"data":null}` | `404 {"error_id":"iface.not_found","args":{"iface_name":"NoSuchIface0"}}` |
| `POST /interfaces/br-lan/boot/True` | 纯文本 `Invalid URL: Cannot parse value …` | `400 {"error_id":"request.invalid_path","message":"请求路径参数格式不正确，请检查取值"}` |
| `POST /interfaces/br-lan/boot/true` | `200 {"data":null}` | `200 {"data":null}`（不变） |
| `DELETE /vlan/{不存在的名字}` | `200` | `200`（删除保持幂等，未改） |

