# 拾光（shiguang）部署与运维手册

> 配合 `README.md`（项目概览 / 快速开始）、`docs/CONFIGURATION.md`（环境变量 / API 摘要 / 已知限制）、`docs/ARCHITECTURE.md`（架构与源码导读）、`docs/ROADMAP.md`（后续计划与技术债）使用。覆盖：内网 vs 对外两种模式、切换步骤、网络与端口、反向代理示例、备份恢复、监控日志、故障排查与上线检查清单。

---

## 1. 先选模式：intranet 还是 public？

| 维度 | `intranet` 内网部署 | `public` 对外部署（默认） |
| --- | --- | --- |
| 适用场景 | 家里局域网：手机、电脑、平板、电视同网访问 | 有公网入口 / 经反向代理对外提供服务 |
| 默认监听地址 | `0.0.0.0`（可用 `SHIGUANG_BIND` 覆盖） | `127.0.0.1`（可用 `SHIGUANG_BIND` 覆盖；Docker 内固定 `0.0.0.0`） |
| 后台 `/admin` | 免口令直接进入（页面显示「内网免密」，无退出登录） | 口令登录（`SHIGUANG_ADMIN_PASSWORD`，Cookie 会话 12h） |
| 上传 | 免口令 | 需要上传口令（未设时回退后台口令） |
| 触发扫描 `POST /api/scan` | 免登录 | 需要后台或上传会话 |
| 浏览端（时间轴 / 详情 / 媒体 / 互动） | 开放 | 默认开放；设置 `SHIGUANG_VIEWER_PASSWORD`（≥8 位）后需要访问口令（前端弹窗，12h Cookie 会话） |
| 上传 / 写接口限流 | 关闭（`upload_rate_per_min=0, write_rate_per_min=0`） | 开启（默认上传 300/min、写接口 60/min，可通过环境变量调整） |
| 启动校验 | 不要求口令 | 后台口令为空或不足 8 位**拒绝启动**；访客口令设置时也必须 ≥8 位 |
| 「不再显示这张」 | 仍按设备生效（匿名请求不会被当成后台预览） | 同左 |
| 写接口跨站防护 | 开启（`Origin` / `Sec-Fetch-Site` 跨站写请求 403） | 开启 |
| 可信反向代理 | 支持 `SHIGUANG_TRUST_PROXY` | 支持 `SHIGUANG_TRUST_PROXY` |
| 安全响应头 / 隐藏过滤 / 回收站 | 保留 | 保留 |

**决策建议**：

- 只在家里 Wi-Fi / 有线局域网用 → `intranet`，最省心；
- 需要从外面（公司、4G/5G）访问 → `public` + HTTPS 反向代理 + 强口令；
- **不要把 `intranet` 的端口直接映射到公网**（启动日志也会警告）。

---

## 2. 切换步骤

配置写在启动目录的 `.env`（`dotenvy` 自动读取；没有 `.env` 也能运行），改完重启进程生效。

### 2.1 内网 → 对外（切到 public）

```ini
SHIGUANG_DEPLOY_MODE=public
SHIGUANG_ADMIN_PASSWORD=换成至少8位的强口令（建议 16 位随机短语）
# 可选：独立上传口令，不设则复用后台口令
# SHIGUANG_UPLOAD_PASSWORD=
# 可选但公网强烈建议：浏览端访问口令（至少 8 位）；设置后打开页面先输入它
# SHIGUANG_VIEWER_PASSWORD=
# 只在经反向代理访问时设置：可信代理 IP / CIDR
# SHIGUANG_TRUST_PROXY=127.0.0.1
```

切换前检查清单：

1. 后台口令 ≥ 8 位且不是默认值；建议同时给上传设置独立口令；
2. 服务里有私人照片且要上公网 → 设置 `SHIGUANG_VIEWER_PASSWORD`（不设则任何能访问页面的人都能看原图 / 视频并互动）；
3. 确认 `.env` 已在 `.gitignore` 中（已忽略），不要提交 / 截图外传；
4. 决定 HTTPS 方案：反向代理终止 TLS（推荐，见第 5 节）或直接暴露自带 HTTPS 8443（自签证书需设备信任）；public 默认只监听 `127.0.0.1`，如果本机没有反向代理而需要直接从局域网 / 公网访问，显式设置 `SHIGUANG_BIND`；
5. 防火墙只放行你需要的端口；不要把明文 8787 暴露到公网；
6. 重启后验证：`GET /api/health` 里 `admin_enabled:true`、`upload_required:true`；无口令访问 `/api/admin/session` 应 401，错误口令 5 次后 429；若设了访客口令，`/api/home` 未登录应 401、`/api/viewer/session` 显示 `required:true`；
7. 重启会让内存里的登录会话全部失效，家里人需要重新登录后台 / 上传 / 浏览端（正常现象）。

### 2.2 对外 → 内网（切到 intranet）

```ini
SHIGUANG_DEPLOY_MODE=intranet
```

- 口令配置保留即可（内网模式忽略，但将来切回 public 不用重新想）；
- 默认监听 `0.0.0.0:8787`，局域网手机 / 电脑直接访问；如果之前在 `.env` 显式写过 `SHIGUANG_BIND=127.0.0.1`，记得删掉或改成 `0.0.0.0`；
- 重启后 `/admin` 直接进入；`GET /api/admin/session` 返回 `{"ok":true,"open":true}`；
- 上传、触发扫描免登录；限流关闭；访客口令忽略；
- 若端口此前暴露在公网，务必同步关掉端口映射 / 防火墙规则。

### 2.3 尽量用环境变量 / `.env`，不要用浏览器端开关

部署模式决定「有没有权限」，必须由服务端启动配置控制；浏览器 / 数据库里的开关在免密模式下谁都能改，不适合作为安全边界。

---

## 3. 网络与端口

| 端口 | 协议 | 默认用途 | 说明 |
| --- | --- | --- | --- |
| `SHIGUANG_PORT`（8787） | TCP HTTP | 主服务 + 内嵌前端 | 监听 IP 由 `SHIGUANG_BIND` 决定：public 默认 `127.0.0.1`（仅本机 / 反向代理），intranet 默认 `0.0.0.0`；**明文** |
| `SHIGUANG_HTTPS_PORT`（8443） | TCP HTTPS | HTTP/1.1 + HTTP/2 | 默认开启，自签证书在 `data/tls/`；`SHIGUANG_TLS_CERT/KEY` 可换正式证书；设 `0/off` 关闭；与 HTTP 共用同一监听 IP |
| 同上端口 | UDP HTTP/3 | QUIC | 由 `SHIGUANG_HTTP3=on/off` 控制；需防火墙放行 UDP；HTTPS 响应带 `Alt-Svc` |

- 局域网访问（intranet 模式）：手机与电脑同一子网 → 浏览器打开 `http://<电脑局域网IP>:8787/`；电视浏览器 / TV 模式用 `/tv`。
- public 模式默认只监听 `127.0.0.1`，需要用 `SHIGUANG_BIND` 显式放开；如果设置了 `SHIGUANG_TRUST_PROXY`（可信代理 IP / CIDR），来自这些代理的请求会按 `X-Forwarded-For` 识别真实客户端 IP，并按 `X-Forwarded-Proto: https` 添加 `Secure` Cookie 与 HSTS。
- 自签证书：SAN 自动包含 `localhost`、`127.0.0.1`、`::1`、主机名、默认出口 IP；**主机名或局域网 IP 变化会自动重签**，设备需要重新信任。
- Windows 防火墙放行（管理员 PowerShell）：

```powershell
# 仅内网 / 局域网使用：放行 8787（TCP）、8443（TCP + UDP）
New-NetFirewallRule -DisplayName "Shiguang HTTP 8787" -Direction Inbound -Protocol TCP -LocalPort 8787 -Action Allow -Profile Private
New-NetFirewallRule -DisplayName "Shiguang HTTPS 8443" -Direction Inbound -Protocol TCP -LocalPort 8443 -Action Allow -Profile Private
New-NetFirewallRule -DisplayName "Shiguang HTTP3 8443" -Direction Inbound -Protocol UDP -LocalPort 8443 -Action Allow -Profile Private
```

> 对外部署时把规则限定为只放行反向代理（如 443/443 UDP），不要放行 8787。

---

## 4. 内网部署建议

- 路由器 / AP 开启「访客网络」或 VLAN 与家庭设备隔离，避免访客设备直接看到照片库（intranet 模式忽略访客口令；若想在局域网也加访问口令，可用 public + `SHIGUANG_BIND=0.0.0.0` + `SHIGUANG_VIEWER_PASSWORD`）；
- 登录自启：`powershell -File tools/install-autostart.ps1`（注册当前用户登录计划任务；卸载 `uninstall-autostart.ps1`）；
- 固定电脑局域网 IP（路由器 DHCP 静态分配），方便手机收藏地址；
- 想更省心可以让路由器 / 内网 DNS 给电脑配一个固定主机名，证书 SAN 会包含主机名；
- 无需在浏览器里点「信任自签证书」也可以直接用 8787 明文；需要装 PWA / 用摄像头相关能力（部分浏览器要求 HTTPS 安全上下文）时再走 8443 并信任证书。

---

## 5. 对外部署建议

### 5.1 推荐拓扑

```
公网 443/TCP+UDP ──► 反向代理（Caddy / Nginx，自动 HTTPS）
                         │  http://127.0.0.1:8787
                         ▼
                    shiguang.exe（SHIGUANG_DEPLOY_MODE=public）
                    data/ uploads/ 均在服务器本地
```

- 让程序只监听本机或仅由防火墙挡住直连；对外只暴露反向代理的 443（以及需要的大文件上传超时 / 大小限制配置）；
- 备份与 `data/`、`uploads/` 放在有权限保护的磁盘目录；注意 `.sgbackup` 与 `data/tls/key.pem` 是明文敏感文件。

> 反向代理在**宿主机本机**（Caddy/Nginx 直连 `127.0.0.1:8787`）时，后端 `.env` 设 `SHIGUANG_TRUST_PROXY=127.0.0.1`；
> 反向代理在 **Docker 容器**里时设 `SHIGUANG_TRUST_PROXY=172.16.0.0/12`（或你的自定义网段）。不设置的话，Secure Cookie / 真实 IP 限流 / HSTS 不会通过转发头生效（但仍可正常访问）。

### 5.2 Caddy 示例（自动 HTTPS，配置最短）

```caddyfile
photos.example.com {
    encode zstd gzip
    request_body {
        max_size 8GB          # 原图 / 视频上传较大；也可按需设更小
    }
    reverse_proxy 127.0.0.1:8787 {
        flush_interval -1     # 关闭响应缓冲，保证视频 Range / 进度流式返回
        transport http {
            read_timeout 0
            write_timeout 0
        }
    }
    header {
        Strict-Transport-Security "max-age=31536000; includeSubDomains"
    }
}
```

### 5.3 Nginx 示例

```nginx
server {
    listen 443 ssl http2;
    listen [::]:443 ssl http2;
    server_name photos.example.com;

    ssl_certificate     /etc/letsencrypt/live/photos.example.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/photos.example.com/privkey.pem;
    add_header Strict-Transport-Security "max-age=31536000; includeSubDomains" always;

    client_max_body_size 0;          # 上传单文件最大 4GB，分片每片 8MB；由应用校验上限
    proxy_request_buffering off;     # 流式转发上传，避免代理先落盘整包
    proxy_buffering off;             # 视频 / 缩略图流式返回
    proxy_read_timeout 3600s;
    proxy_send_timeout 3600s;

    location / {
        proxy_pass http://127.0.0.1:8787;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header Range $http_range;
        proxy_set_header If-Range $http_if_range;
    }
}
```

```nginx
server {
    listen 80;
    server_name photos.example.com;
    return 301 https://$host$request_uri;
}
```

### 5.4 经反向代理部署的注意点（现状）

1. **必须配置 `SHIGUANG_TRUST_PROXY`**：只有对端地址在可信列表里的请求才采信 `X-Forwarded-For` / `X-Forwarded-Proto`。配置后：
   - HTTPS 由代理终止时，登录会话 Cookie 自动带 `Secure`，响应带 `Strict-Transport-Security`；
   - 限流与登录失败锁定按真实客户端 IP 计算，不再全家共用一个桶；
   - 代理本身必须转发 `Host` 与 `X-Forwarded-For` / `X-Forwarded-Proto`（Caddy 默认转发；Nginx 按 5.3 示例配置）。
2. **写接口跨站防护**：所有非 GET/HEAD/OPTIONS 的 `/api/*` 请求会检查 `Origin` 与 `Sec-Fetch-Site`，跨站请求返回 403。反向代理不要改写 `Host`，否则同源判断会把正常写请求拒绝。
3. **浏览端访问口令（可选）**：设置 `SHIGUANG_VIEWER_PASSWORD` 后，时间轴 / 详情 / 原图 / 视频 / 搜索 / 互动都需要先在页面输入访问口令（Cookie 12h）；`/api/health`、后台 `/admin`、上传 `/upload` 各自独立，不被访客口令阻挡。不设置则任何能访问页面的人都能浏览与下载。注意开启后 `/tv` 首次打开也需要在电视浏览器里输入一次口令（可用手机 / 蓝牙键鼠或临时关闭访客口令）。
4. **默认监听收紧**：public 模式默认只绑 `127.0.0.1`，配合本机反向代理即可；不要为了省事把 8787 绑定 `0.0.0.0` 并直接映射到公网（明文口令 / Cookie）。Docker 容器内需要 `SHIGUANG_BIND=0.0.0.0`，安全性由 `ports: - "127.0.0.1:8787:8787"` 与反向代理保证。
5. **HTTP/3**：由反向代理提供 QUIC（Caddy 默认支持 443/UDP），或直连程序 8443 并放行 UDP；两者选其一即可。
6. **跨域前端（已支持带凭据）**：配置 `SHIGUANG_CORS_ALLOW_ORIGIN` 后，后端启用 `allow_credentials` 并显式列出允许的请求头（`Content-Type` / `Range` / `If-Range` / `X-Viewer-Id` / 口令头等）；前端需以 `VITE_API_BASE=https://后端地址` 构建（请求自动使用 `credentials: 'include'`，会话 Cookie 可跨域携带）。仍推荐同域反向代理（如 `photos.example.com` + `/api`），少一层预检与 Cookie 域名问题。
7. **隐私**：详情接口与下载包含 EXIF（含可能存在的 GPS）；TV 天气会向 `api.open-meteo.com` 发送浏览器定位；共享原图前请知悉。

### 5.5 Docker / Docker Desktop 部署

项目自带多阶段 `Dockerfile`、`docker-compose.yml` 与可选的 `docker-compose.caddy.yml`：

- 阶段 1 `node:24-alpine` 构建前端（默认 npmmirror）；
- 阶段 2 `rust:1.100-bookworm` 构建 release（默认 USTC crates 镜像，编译期把 `web/dist` 嵌进二进制）；
- 阶段 2 的 release 开启 `lto = "thin"` / `codegen-units = 1` / `strip`，首次构建约需数分钟属正常（二进制更小）；
- 阶段 3 `debian:bookworm-slim` + `ffmpeg` + `tini`，以非 root 用户（uid/gid 10001）运行；`docker stop` 会发 SIGTERM，程序优雅退出并截断 WAL。

#### 5.5.1 快速开始（Docker Desktop / Windows / macOS）

```powershell
# 1) 准备目录
mkdir photos, data

# 2) 项目根目录放 .env（可复制 .env.example 改）——至少：
#    SHIGUANG_DEPLOY_MODE=public
#    SHIGUANG_ADMIN_PASSWORD=至少8位的强口令
#    SHIGUANG_VIEWER_PASSWORD=可选的浏览端访问口令

# 3) 构建并启动
docker compose up -d --build

# 4) 查看状态 / 日志
docker compose ps
docker compose logs -f shiguang

# 5) 打开 http://127.0.0.1:8787/  （后台 /admin，上传 /upload）
```

要点：

- **目录挂载**：`./photos` → 容器 `/media`（媒体目录；上传的文件落在 `./photos/uploads/日期/`）；`./data` → 容器 `/data`（数据库、缩略图、代理、回收站、备份、自签 TLS）；项目里的 `uploads/` 也可直接改名/拷贝到 `photos/` 或在 compose 里另加挂载。
- **端口**：默认 `127.0.0.1:8787:8787`，仅本机 / 本机反向代理可访问。若要在局域网直接用（intranet 模式），把 `docker-compose.yml` 的 ports 改成 `"8787:8787"`；若想用自带 HTTPS，映射 `8443:8443`（TCP）与 `8443:8443/udp` 并把 `SHIGUANG_HTTPS_PORT` 改回 `8443`。
- **环境变量**：compose 的 `environment` 固定了容器内路径与内嵌前端（`/media`、`/data`、`SHIGUANG_BIND=0.0.0.0`、`SHIGUANG_WEB_MODE=embed`、清空 `SHIGUANG_WEB_DIR`），其余从 `.env` 读取（`SHIGUANG_DEPLOY_MODE`、口令、`SHIGUANG_LOG_*` 等）。`.env` 里原本给 Windows 写的 `SHIGUANG_MEDIA_DIR`、`SHIGUANG_DATA_DIR`、`SHIGUANG_WEB_DIR` 会被覆盖，不影响容器。
- **ffmpeg**：镜像内置 Linux ffmpeg，不需要拷贝 `tools/ffmpeg`（那是 Windows exe）；`SHIGUANG_FFMPEG` 无需设置。
- **数据迁移**：把现有 Windows 的 `data/` 整个复制到项目根的 `./data/`、原图目录复制/挂载到 `./photos/`，启动后自动沿用数据库（路径存的是相对媒体目录，保持一致即可）；原 TLS 证书里 SAN 是旧主机名/IP，换域名后建议用反向代理 HTTPS 或删掉 `data/tls` 重新生成。
- **Linux 宿主机权限**：容器以 uid/gid 10001 运行，bind mount 的目录需可写：`sudo chown -R 10001:10001 data photos`（Docker Desktop Windows/macOS 通常无需处理）。也建议把 `photos` 设为只读挂载（`./photos:/media:ro`）并关闭上传，或只给 `uploads` 子目录可写。
- **日志**：compose 已给容器日志做 `json-file` 10MB×3 轮转；程序内部文件日志可通过 `.env` 的 `SHIGUANG_LOG_FILE=/data/logs/shiguang.log` 开启（并自动按 `SHIGUANG_LOG_KEEP_DAYS` 清理）。

#### 5.5.2 公网 HTTPS：叠加 Caddy

`deploy/Caddyfile` 已内置（自动 HTTPS + HTTP/3 + 大文件上传 + 关闭缓冲 + HSTS）：

```powershell
# DNS 把 photos.example.com 解析到本机，安全组放行 80/TCP、443/TCP、443/UDP
$env:SHIGUANG_DOMAIN = "photos.example.com"
docker compose -f docker-compose.yml -f docker-compose.caddy.yml up -d --build
```

`docker-compose.caddy.yml` 会：

- 启动 `caddy:2-alpine` 容器，443/80 对外；内部通过 `shiguang:8787` 访问后端；
- 给 shiguang 注入 `SHIGUANG_TRUST_PROXY=172.16.0.0/12`，让 Secure Cookie / 真实 IP 限流 / HSTS 生效；
- 需要 `.env` 里已设置 `SHIGUANG_DEPLOY_MODE=public`、`SHIGUANG_ADMIN_PASSWORD`、建议同时设置 `SHIGUANG_VIEWER_PASSWORD`。

> 如果使用宿主机 Nginx 而不是 Caddy：参考 `deploy/nginx.conf.example`，后端 `.env` 设 `SHIGUANG_TRUST_PROXY=127.0.0.1`。

#### 5.5.3 常用命令

```powershell
docker compose up -d --build        # 构建并后台启动
docker compose restart shiguang     # 重启（改 .env 后）
docker compose down                 # 停止并移除容器（数据在 ./data 和 ./photos，不受影响）
docker compose logs --tail=100 shiguang
docker exec -it shiguang sh          # 进入容器排查（容器内二进制 /app/shiguang）
```

#### 5.5.4 构建参数（可选）

compose 支持覆盖构建参数（`docker-compose.yml` 顶部已引用）：

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `NODE_IMAGE` | `node:24-alpine` | 前端构建镜像 |
| `RUST_IMAGE` | `rust:1.100-bookworm` | Rust 构建镜像（需 ≥ 1.100.1） |
| `NPM_REGISTRY` | `https://registry.npmmirror.com` | 前端依赖源 |
| `CARGO_MIRROR` | `https://mirrors.ustc.edu.cn/crates.io-index/` | crates 稀疏索引源（留空走 crates.io） |
| `DEBIAN_MIRROR` | `http://mirrors.ustc.edu.cn` | apt 源主机（默认 USTC 镜像；留空用官方 deb.debian.org） |

---

## 6. 备份与恢复 SOP

### 6.1 备份包含什么？

后台「数据 → 备份」生成的 `.sgbackup`（位于 `data/backups/`）包含：

- `shiguang.db`（用 `VACUUM INTO` 得到的一致性快照）
- `data/` 根目录文件（如 `places.json`）
- `data/tls/`（证书与私钥）
- `data/trash/`（回收站文件）

清单同时记录数据库迁移版本（`schema_version`），恢复时据此拒绝来自更新版本程序的备份。

**不包含**：原始媒体目录 / `uploads/`、`data/thumbs/`、`data/proxies/`、`data/live/`（这些可由原文件重建或体量大）。

### 6.2 完整备份建议

| 内容 | 方式 |
| --- | --- |
| 数据库 / 设置 / TLS / 回收站 | 后台创建 `.sgbackup`，自动备份默认每 24h（`SHIGUANG_BACKUP_HOURS`），保留最近 7 份（`SHIGUANG_BACKUP_KEEP`） |
| 原始照片 / 视频 / `uploads/` | 用系统级同步工具定期备份到另一块盘 / NAS（如 Windows `robocopy /MIR` 或网盘同步）；**注意 `data/` 在媒体目录里时排除它**，或直接把 `data/` 也整目录一起备份 |
| 异地副本 | 建议至少一份离线 / 异地副本；`.sgbackup` 是明文，含私钥与数据库，注意妥善保存 |

示例（PowerShell，媒体目录 `D:\Photos`，备份盘 `E:\PhotosBackup`，仅示意，按实际改）：

```powershell
# 媒体原文件镜像（排除 data / target / web）
robocopy D:\Photos E:\PhotosBackup /MIR /XD data target web /R:2 /W:3 /LOG+:E:\backup-log.txt
# 另把项目里的 data\backups 与 .env 复制到安全位置
robocopy D:\Photos\data\backups E:\ShiguangData\backups /E /R:2 /W:3
```

### 6.3 恢复步骤

1. 停掉 shiguang 进程（恢复在启动阶段应用）；
2. 后台「数据」页上传 / 选择备份并点恢复（或手动把 `.sgbackup` 导入为待恢复）；程序会把待恢复内容暂存并在**下次启动前**校验数据库 `quick_check`；
3. 启动 `shiguang.exe`：先保留当前数据库到 `data/backups/pre-restore-<时间>/`，再替换数据库、还原 `tls/` 与 `trash/` 等，并清理待恢复目录；
4. 启动日志出现「备份恢复完成」即成功（`RUST_LOG=shiguang=debug` 可看到「已应用待恢复备份」等启动步骤细节）；
5. **注意**：备份恢复不包含原图；只恢复数据库后若原图已被移走，后台「数据」页会用「缺失文件」列出并支持重定位。跨版本恢复已做保护：备份清单记录数据库迁移版本，来自更新版本程序的备份会被拒绝恢复并提示（旧版无版本字段的备份仍兼容）；恢复较旧版本的备份后，启动时会自动执行未应用迁移。升级前仍建议先做 `.sgbackup` + 原图目录备份。

---

## 7. 日志、监控与日常巡检

| 项 | 配置 / 位置 |
| --- | --- |
| 日志级别 | `RUST_LOG=shiguang=info,tower_http=warn`（默认）；排查时 `shiguang=debug`。启动步骤的逐条日志（配置摘要、数据库检查、监听启动、扫描开始 / 结束、Live 配对、迁移前备份等）默认降为 `debug`，启动时 `info` 级别只看到启动横幅与告警 / 错误 |
| 启动横幅 | 启动完成时在 stdout 打印 Rocket 风格横幅：ASCII 标题 + 分组参数表（运行环境：版本 / 构建时间 / 平台 / PID / 启动耗时 / CPU 逻辑核心 / Tokio Worker；网络与协议：部署模式 / HTTP·HTTPS·HTTP3 实际状态 / 可信代理 / 口令 / 限流；存储与外部工具：媒体 / 数据目录、数据库大小与 WAL、磁盘可用空间、配额、前端资源模式、ffmpeg；后台任务与功能：文件监听、扫描状态、自动备份、数据库维护、上传并发、代理缓存、回收站、日志输出）。交互式终端带颜色（Windows 自动开启 VT），`NO_COLOR` / `TERM=dumb` / 非 TTY 输出同布局纯文本 |
| 日志文件 | `SHIGUANG_LOG_FILE=data/logs/shiguang.log`（按天滚动 `shiguang.YYYY-MM-DD`；启动时按 `SHIGUANG_LOG_KEEP_DAYS`（默认 30 天）清理过期日志，0 = 不清理）。开启后启动横幅仍写 stdout，并在日志中额外记录一条「服务已就绪」 |
| JSON 日志 | `SHIGUANG_LOG_FORMAT=json`（便于 ELK / Loki 采集）；不打印装饰性横幅，改为输出一条结构化「拾光已就绪」事件（version / git_sha / deploy_mode / http_url / https / http3 / cpu_cores / tokio_workers / pid / media_dir / data_dir / watcher / backup / startup_ms） |
| 请求追踪 | 每个请求响应带 `X-Request-Id`。所有 `/api/*` 请求完成以结构化事件 `event=http.request.completed` 记 info（target `shiguang::timing`，字段 `request_id / http_method / http_route / http_target / http_status / scheme / client_ip / duration_ms / duration_us`）；handler / service / repository 各步骤以 `event=step.completed` 记 debug（`RUST_LOG=shiguang::timing=debug` 看全部步骤）；步骤超过 `SHIGUANG_SLOW_STEP_MS`（默认 100ms）记 `step.slow`、请求超过 `SHIGUANG_SLOW_REQUEST_MS`（默认 500ms）记 `http.request.slow`（带 `threshold_ms`），默认日志级别即可定位慢 API 与慢步骤 |
| 优雅退出 | SIGTERM / Ctrl+C / Windows 控制台关闭·注销·关机触发；关闭控制台时后台等待窗口缩短到约 0.8s，随后 `PRAGMA optimize` + `wal_checkpoint(TRUNCATE)`（强制结束进程时依赖 SQLite WAL 自身恢复） |
| 健康检查 | `GET /api/health`（`ok / version / scan_running / scan_processed / scan_total / proxy_active / admin_enabled / upload_required / viewer_required`；管理员会话额外带 `media_dir / data_dir`） |
| 后台巡检 | `/admin` →「数据」：数据健康、缺失文件、回收站、重复 / 相似照片、备份列表、磁盘剩余、二维码 |
| 存储清理 | 代理缓存（HEIC / 视频 / >3840px 大图显示代理）默认上限 20GB 按最久未使用清理（`SHIGUANG_PROXY_MAX_GB`）；回收站保留 30 天（`SHIGUANG_TRASH_DAYS`）；上传临时文件与会话元数据启动时清理 24h 前残留 |
| 数据库维护 | 运行期每 12 小时 `PRAGMA optimize` + PASSIVE WAL checkpoint；退出时 `PRAGMA optimize` + `wal_checkpoint(TRUNCATE)`；启动 `PRAGMA quick_check` |

建议定期检查：磁盘剩余 ≥ 20%、`data/backups/` 有最近备份、日志目录大小、`/api/health` 正常、`data/trash/` 是否异常堆积。

---

## 8. 故障排查表

| 现象 | 可能原因 | 处理 |
| --- | --- | --- |
| 启动报「对外部署需要设置至少 8 位的 SHIGUANG_ADMIN_PASSWORD」 | public 模式未配口令或口令 < 8 位 | 在 `.env` 设 ≥8 位口令，或改 `SHIGUANG_DEPLOY_MODE=intranet` |
| 启动报「已有另一个拾光实例在使用数据目录」 | 单实例锁 `data/locked` 被占用 | 关掉已运行的实例；不要直接删锁文件 |
| 启动报端口绑定失败 | 8787 / 8443 被占用 | 改 `SHIGUANG_PORT` / `SHIGUANG_HTTPS_PORT`，或停掉占用进程 |
| 启动报数据库 quick_check 未通过 | 数据库损坏 | 先备份整个 `data/`，从 `data/backups/` 或 `.sgbackup` 恢复 |
| 后台 404「后台未启用」 | public 模式未设后台口令（不会启动）或访问了错误端口 | 检查启动日志与 `.env`；内网模式正常应直接进入 |
| 后台 401 / 上传 401 | 口令不正确 / 会话过期 / 连续失败被锁 | 等待 60 秒；确认口令无多余空格；重启会清空会话 |
| 后台或上传 429 | IP 限流或口令错误次数过多 | 等待窗口重置；内网可切 intranet 关闭限流；经代理环境见 5.4 |
| 上传返回 507 | 磁盘低于 `SHIGUANG_MIN_FREE_MB` 或超出 `SHIGUANG_STORAGE_QUOTA_GB` | 清空间 / 调配额 / 清理回收站 |
| 上传大文件失败 / 中断 | 代理 `client_max_body_size` / 超时；浏览器网络中断 | 确认代理配置；前端小文件 XHR 30s、分片 120s 无进度停滞看门狗，会自动重试并从服务端偏移续传（最多 4 次 / 409 冲突先重新 init 对齐）；分片发送前先转内存 Blob（规避 iOS Safari XHR 对 `File.slice()` 不触发响应事件的问题）；上传中切页不会中止；完成页可点「重试失败项」（保留已成功项）；刷新后重新选择同一文件也会按指纹续传 |
| 上传进度中途停住不动 | 连接被静默掐断 / 网络抖动 / 代理超时 | 分片连续 120 秒无进度（小文件 30 秒）自动中断重试（最多 4 次），仍失败则把该项标为失败并继续其余文件；可看服务端日志有无「收到上传文件 / 分片上传完成」；完成后点「重试失败项」。**iPhone 锁屏 / 切到其他 App 会暂停网页上传**（页面已申请 Screen Wake Lock），需保持屏幕常亮并停留在上传页 |
| iPhone 相册选多个视频后要等一会才开始上传 | iOS 在系统层导出 / 转码 HEVC、iCloud 原片需先下载 | 属 iOS 相册 / Safari 行为；页面显示等待提示（最长 180s）；可让相册选择器「选项 → 格式」选「当前」、减少单次选择数量或关闭 iCloud 优化存储 |
| 视频无法播放 / 一直「预览准备中」 | ffmpeg 未找到 / 代理转码失败冷却中 | 看启动横幅的 `ffmpeg` 一行与 `data/proxies`；检查 `tools/ffmpeg/`；稍后重试或 `?force=1` |
| 缩略图缺失 | ffmpeg 缺失或原文件损坏 | 看后台「数据→缺失」；检查原文件与扩展名 |
| iPhone 打不开 HTTPS | 自签证书未信任 | 安装并信任证书，或使用正式证书（`SHIGUANG_TLS_CERT/KEY`），内网可用 8787 |
| 手机打不开页面 | 防火墙 / 不同网段 / 路由器 AP 隔离 | 放行 8787；确认同一局域网；公司 Wi-Fi 常有客户端隔离 |
| 电视 / 手机连不上 HTTP/3 | UDP 8443 未放行或浏览器不支持 | 放行 UDP；不支持时自动回退 HTTPS TCP / HTTP |
| 修改主题 / 样式不生效 | 运行的是内嵌前端或旧缓存 | 重新 `npm run build`；确认 `.env` 的 `SHIGUANG_WEB_MODE=static`（或重新 release 构建）；强制刷新 / 清 PWA 缓存 |
| 改了 `web/dist` 但 exe 没变化 | release 是编译期 `rust-embed` 内嵌的 | 需重新 `cargo build --release` 并替换 exe，或临时用 `SHIGUANG_WEB_MODE=static` |
| 文件放入目录后没自动出现 | 网络共享 / 系统通知不支持；被跳过规则排除 | 后台手动扫描或 `POST /api/scan`；确认不在 `data/`、隐藏目录、`web/` 等项目目录 |
| 局域网手机访问不了 public 模式 | public 默认只监听 `127.0.0.1` | 本机使用不需要改；局域网直接访问请改用 `SHIGUANG_DEPLOY_MODE=intranet`（默认 `0.0.0.0`），或设 `SHIGUANG_BIND=0.0.0.0` |
| 打开页面只看到访问口令弹窗 | 设置了 `SHIGUANG_VIEWER_PASSWORD` | 输入访问口令；管理员可访问 `/admin`（走后台口令）、上传走 `/upload`（走上传口令），均不受访客口令阻挡 |
| 浏览器提示页面请求 403「跨站请求被拒绝」 | 反向代理改写了 `Host`，导致同源判断不通过 | 让代理保留原始 `Host`（Caddy 默认；Nginx 保留 `proxy_set_header Host $host;`） |
| 经代理后仍没有 Secure Cookie / 限流按代理 IP 算 | 未设 `SHIGUANG_TRUST_PROXY` 或地址段不匹配 | 宿主机代理设 `127.0.0.1`；Docker 容器代理设 Docker 网桥网段（如 `172.16.0.0/12`） |
| Docker 容器一直重启 / `docker compose ps` 显示 Exited | `.env` 缺少 public 必填口令、media 目录不可写、或文件锁被占用 | `docker compose logs shiguang` 看具体报错；补齐 `.env` 口令；确认 `./photos`、`./data` 可写（Linux `chown -R 10001:10001 data photos`） |
| Docker 中上传 / 转码提示找不到 ffmpeg | 镜像构建异常或手动覆盖了 `SHIGUANG_FFMPEG` | 用项目 Dockerfile 重新构建（内置 apt ffmpeg）；不要在 `.env` 里指向 Windows `tools/ffmpeg/*.exe` |
| Docker / 局域网设备打不开映射端口 | compose 默认只映射到 `127.0.0.1:8787` | 需要局域网访问把 ports 改为 `"8787:8787"` 并使用 intranet 模式 |
| 升级后页面还是旧的 | 服务（尤其 Docker）仍用旧镜像 / 旧 PWA 缓存 | `docker compose up -d --build`；强制刷新或清站点数据；确认没有旧进程占用端口 |
| TV 模式大照片出现黑色网格 / 黑线闪烁 | 手机原图超过电视 / 机顶盒 GPU 最大纹理边长（常见 4096）被拆块合成 | 确认运行的是新版程序（最长边 >3840 的照片会走 3840px 显示代理，见 `README.md` / `docs/ARCHITECTURE.md`）；仍复现请记录电视型号、浏览器内核与具体照片（若 3840 代理在旧电视上触发纹理上限，可将上限调回 3200/2560） |
| 改了前端样式但页面还是旧版 | 前端未重新构建、`.env` 未启用 static 目录、或 exe 是旧的内嵌构建 | `cd web && npm run build`；确认 `.env` 设置 `SHIGUANG_WEB_DIR=web/dist`（static 模式）或重新构建 release；强制刷新 / 清 PWA 缓存 |

---

## 9. 对外上线前安全检查清单

- [ ] `SHIGUANG_DEPLOY_MODE=public`
- [ ] `SHIGUANG_ADMIN_PASSWORD` ≥ 16 位随机值；上传口令独立且同样强
- [ ] `SHIGUANG_VIEWER_PASSWORD` 已设置（≥8 位，建议 12+）；确认未登录时 `/api/home` 返回 401、页面显示访问口令弹窗
- [ ] `.env` 权限仅管理员可读；不进版本库、不截图外传
- [ ] 监听地址为 `127.0.0.1`（默认）或 Docker 内 `0.0.0.0` + 宿主机端口仅绑定 `127.0.0.1`；公网只开放反向代理 443（TCP/UDP）
- [ ] 反向代理保留 Host 并转发 `X-Forwarded-For` / `X-Forwarded-Proto`；程序已设 `SHIGUANG_TRUST_PROXY`
- [ ] 反向代理配置 HTTPS（HSTS 已由程序与代理示例添加）、大文件上传超时、关闭缓冲
- [ ] 写接口跨站防护生效（跨站 Origin 的写请求返回 403）
- [ ] 备份已跑过一次并可完成一次恢复演练；原图目录有独立备份（`.sgbackup` 不含原图）
- [ ] 磁盘剩余、日志目录（`SHIGUANG_LOG_KEEP_DAYS`）、代理缓存上限已确认
- [ ] 用无痕窗口验证：`/api/admin/session` 401、错误口令 5 次锁定、`/api/upload/check` 401、上传/写接口限流生效、Secure Cookie 与 HSTS 响应头存在
- [ ] 如需进一步加固：按 `docs/ROADMAP.md` 继续实现 EXIF GPS 隐藏、孤儿缓存清理、Host 头校验等未做项
