# Search Hub

一个可在本地运行的多源搜索工作台：Rust / Actix Web / reqwest / rusqlite 后端，React / TypeScript / Vite / Tailwind CSS / shadcn/ui 前端，同时提供 CLI 与 MCP stdio 服务。

## 并发工作流

只有一条执行拓扑：**查询分发 → 多源并发抓取 → 聚合 → 本地过滤 → 本地排序 / 微型 Agent → 格式输出**。没有串行搜索链。界面以搜索和结果为中心；搜索源页提供独立的节点蓝图画布，过滤规则和模型连接在设置页配置。

- 并发检索 Wikipedia、Open Library、Hacker News；另内置可选的 Keenable、Exa、Tavily、Brave HTTP 搜索源；支持 SearXNG JSON、受限本地 CLI 和 MCP stdio 工具作为自定义搜索源。
- 本地模式：按查询相关性排序，排除指定词和域名，规范化 URL 去重，再按可配置的标题相似度去重。
- Agent 模式：先做确定性的词项 / 域名 / URL 过滤，再由 OpenAI 兼容模型**两轮决策**：制定筛选准则，再判断保留项及跨 URL 语义重复；索引验证不通过或调用失败则回退本地模式。
- 结果页显示每一步数量、警告及 Agent 决策记录，支持 JSON / Markdown / Plain Text 格式复制；CLI 和 MCP 调用同一并发引擎。
- CLI / MCP 既可以作为 Search Hub 的调用入口，也可在显式放行可执行文件后作为并发搜索源；不会通过 shell 运行命令。

## 用法

1. 搜索页输入关键词或点击示例；默认并发搜索所有已启用的来源，可在来源菜单中选取子集。
2. 浏览结果并按来源切换；侧栏显示过滤前后数量。需要时展开运行详情或复制 JSON / Markdown / 纯文本。
3. 搜索源页从节点库拖入 HTTP/CLI/MCP 来源，右侧编辑参数；内置来源可编辑名称、说明与返回上限，自定义来源还可编辑接口/命令配置。拖动节点调整布局；连接来源到聚合节点会启用它，删除这条边会停用它。所有来源仍并发执行，蓝图布局跨刷新保存。筛选与模型页编辑本地规则、模型 URL 和密钥环境变量名。

## Workspace 结构

| Crate | 职责 |
| --- | --- |
| `crates/core` | 数据类型、URL 与标题去重、本地规则过滤和相关性排序（无网络/数据库依赖） |
| `crates/sources` | Wikipedia、Open Library、Hacker News 及自定义 JSON 源适配器 |
| `crates/storage` | SQLite 持久化、迁移与配置校验 |
| `crates/connectors` | 受白名单限制的 CLI 与 MCP stdio 搜索源 |
| `crates/service` | 多源并发聚合、两步 Agent 过滤与本地回退 |
| `crates/api` | Actix Web API 和前端静态文件服务 |
| `crates/cli` | `search-hub` 可执行文件，CLI 和 MCP stdio |

依赖方向为 `cli/api → service → sources/connectors/storage → core`，CLI 与 HTTP 复用同一搜索服务。

## 本地启动

需要 Rust 1.85+、Node.js 20+、npm。首次运行：

```bash
cd web && npm ci && npm run build && cd ..
cargo run -- serve
```

打开 `http://127.0.0.1:8080`。默认仅监听回环地址；数据写入 `data/search-hub.sqlite`。启动开发版前端可用 `cd web && npm run dev`，它会将 `/api` 代理到本地 8080 端口。

改变数据库路径：

```bash
SEARCH_HUB_DB=/path/to/search-hub.sqlite cargo run -- serve --bind 127.0.0.1:8080
```

### 命令行

```bash
cargo run -- sources
cargo run -- search "rust programming" --limit 10
cargo run -- search "rust programming" --sources wikipedia,openlibrary
OPENAI_API_KEY=... cargo run -- search "rust programming" --ai
```

CLI 输出 JSON。已禁用的源不会被搜索，即使传入 `--sources`。

### MCP

在 MCP 客户端注册 stdio 服务，例如：

```json
{
  "mcpServers": {
    "search-hub": {
      "command": "/absolute/path/to/search-hub/target/release/search-hub",
      "args": ["mcp"],
      "env": { "SEARCH_HUB_DB": "/absolute/path/to/search-hub/data/search-hub.sqlite" }
    }
  }
}
```

用 `cargo build --release` 编译后再填入可执行文件路径。可用工具：`search`（query、sources、limit、mode=local|ai）与 `list_sources`。MCP 使用 JSON-RPC 2.0 stdio 传输，兼容 2025-03-26 协议版本。

### 添加搜索源

配置页可添加 SearXNG 兼容的搜索接口 URL（例如 `https://search.example/search`）。Search Hub 会附加 `q` 和 `format=json` 参数，读取响应的 `results` 数组：

```json
{"results": [{"title": "Example", "url": "https://example.org/article", "content": "Preview"}]}
```

只接受 HTTPS 或本机 HTTP 接口；不支持在源 URL 中内嵌凭证。新建自定义来源默认停用，可在保存前输入测试查询查看解析后的示例标题，保存后再运行一次测试记录最近测试状态与耗时，确认可用后单独启用；测试请求可能触发第三方计费。更改配置会清除旧测试状态；启用状态不等同于测试通过。内置源不可删除，连接方式固定，但可以更改名称、说明、单源结果上限（1–50）和启用状态。自定义源可以修改和删除。

### 内置 HTTP 搜索源

新装环境和旧 SQLite 数据库都会列出 Keenable、Exa、Tavily 和 Brave Search；这四个来源**默认关闭**，在「搜索源蓝图」连接聚合节点后参与并发搜索。连接地址和适配器固定，节点可编辑名称、说明和结果上限，缺少凭据时该来源显示运行警告，不影响其他来源。密钥只从服务端环境变量读取，不写入数据库，也不通过网页填写。

| 来源 | 服务端环境变量 | 说明 |
| --- | --- | --- |
| [Keenable](https://docs.keenable.ai/api-reference/search) | 可选 `KEENABLE_API_KEY` | 无密钥走免费限频 `/v1/search/public`；有密钥走正式接口 |
| [Exa](https://exa.ai/docs/reference/search) | `EXA_API_KEY` | POST 搜索并读取 highlights |
| [Tavily](https://docs.tavily.com/documentation/api-reference/endpoint/search) | `TAVILY_API_KEY` | POST 基础搜索 |
| [Brave](https://api-dashboard.search.brave.com/documentation/services/web-search) | `BRAVE_API_KEY` | GET Web Search，单次最多 20 条 |

这些第三方 API 可能计费或限流；需自行开通服务、遵循其条款并提供凭据。所有内置来源仍受 8 秒请求超时和 2 MiB 响应上限约束；供应商认证请求不会跟随 HTTP 重定向。运行日志不记录请求 URL 或密钥。

模型密钥只能使用 `OPENAI_API_KEY`（默认）或 `SEARCH_HUB_MODEL_*` 专用环境变量名；不能把搜索源密钥选为模型密钥。若旧数据库使用其他模型密钥变量名，请在设置页改为专用变量，并在运行环境中设置对应密钥；旧配置在更正前不会用于 Agent 请求。

### Docker 部署

需要 Docker Engine 与 Compose 插件：

```bash
# 在 shell 环境里提供所需密钥（也可放在不提交到 Git 的 .env 文件中）
docker compose up --build -d
docker compose logs -f search-hub
```

默认只向宿主机 `127.0.0.1:8080` 开放（无内置登录认证，不建议直接公开到公网）；如需更改宿主机端口可设置 `SEARCH_HUB_PORT`；如需在受信任的反向代理后访问，可设置 `SEARCH_HUB_HOST_BIND`。镜像分阶段构建 React 静态文件与 Rust 后端，运行时只含二进制、静态资源和 CA 证书，以非 root 用户运行；SQLite 位于命名卷 `search-hub-data`，重建容器不丢配置和运行历史。备份前停止容器并备份该卷，避免复制未完成的 SQLite 写入。Compose 不预设 CLI/MCP 命令白名单；要启用外部程序需自行安全地挂载可执行文件并设置 `SEARCH_HUB_ALLOWED_COMMANDS`。

### GHCR 镜像

GitHub Actions 会在 PR 上验证 Docker 构建，**不会从 PR 发布镜像**。合并到 `main` 后，工作流使用仓库内置 `GITHUB_TOKEN` 发布 `ghcr.io/code-with-magic/search-hub:latest` 和 `sha-<短提交号>`；推送 `v*` Git 标签时发布同名版本标签（例如 `v1.0.0`）。目前使用 GitHub 托管的 x86_64 runner，发布镜像仅面向 `linux/amd64`。首次发布后，GHCR 包可能默认是私有的：需要公开拉取时，在仓库的 Packages 设置里将包设为 Public；私有包需先以有权限的 GitHub 凭据登录 GHCR。

拉取已发布的镜像（需先等 `main` 或版本标签触发发布），可以使用：

```bash
docker pull ghcr.io/code-with-magic/search-hub:latest
docker run -d --name search-hub -p 127.0.0.1:8080:8080 \
  -v search-hub-data:/app/data \
  --env-file .env \
  ghcr.io/code-with-magic/search-hub:latest
```

`.env` 中只放需要的服务端密钥；不要提交到 Git。也可不使用 `--env-file`，在不需要第三方密钥时直接启动。镜像仍将 SQLite 写入 `/app/data`，因此必须保留数据卷；避免将无认证的服务直接暴露到公网。

### CLI / MCP 作为搜索源

搜索源页可以选择 HTTP、CLI 或 MCP 类型。外部进程只能运行**服务端显式允许的绝对路径**；启动服务时设置逗号分隔的白名单，例如：

```bash
SEARCH_HUB_ALLOWED_COMMANDS=/opt/search/bin/my-cli,/opt/search/bin/my-mcp cargo run -- serve
```

- CLI：填写可执行文件绝对路径，启动参数**每行一个**，其中一个参数必须包含 `{query}`。程序 stdout 需输出 `{"results":[{"title":"...","url":"https://...","snippet":"..."}]}` JSON。
- MCP：填写 stdio 服务的可执行文件绝对路径、参数（每行一个）与搜索工具名。客户端按 2025-03-26 协议握手，调用工具时传 `{"query":"..."}`；工具的 text content 需为同样的 `results` JSON。
- 两者都直接执行放行的程序、无 shell 插值；每个来源 8 秒超时，失败仅作为该来源的警告。服务启动时不设白名单则禁用这两种来源，即使数据库里保留旧配置也是如此。不要放行 shell 解释器或不受信任的程序。

### 配置 AI 模型

配置页填写 OpenAI 兼容的 API base URL（以 `/` 结尾，例如 `https://api.openai.com/v1/`）、模型名及密钥环境变量名（默认 `OPENAI_API_KEY`）。在启动服务的环境中设置对应变量，再在搜索页选择 Agent。若密钥尚未配置，搜索页会禁用 Agent 并给出配置入口。兼容接口需接受 `chat/completions` 和 JSON 对象格式输出；不支持时自动退回本地过滤与排序。Agent 最多分析前 60 条候选，之后的候选保留本地顺序。

### 运行日志

每次搜索返回 `trace`（本次运行 ID、总耗时及逐来源/排序/本地筛选/Agent/输出的起始时间与耗时）。「运行日志」页面可查看最近 30 次运行记录及结果，记录仅存于本机 SQLite；超出 30 次自动清理。Agent 失败会记录回退原因，其他来源失败不会中断并发检索。未记录因参数校验失败而未开始的请求。

## 接口

`GET /api/search` 保持一次返回完整 JSON；`GET /api/search/stream` 使用相同查询参数，逐行发送 NDJSON：每个来源完成时发送 `progress`（临时本地筛选结果、已完成数和警告），全部完成并完成可选 Agent 后发送 `complete`（与普通接口相同的最终响应），失败发送 `error`。临时结果可能在后续跨源去重或 Agent 判断后变化；仅最终结果写入运行日志。

`POST /api/sources/test` 接受 `{ "q": "rust", "source": { ...来源配置... } }`，仅测试草稿不保存状态；`POST /api/sources/{id}/test` 接受 `{ "q": "rust" }`，可测试已保存但未启用的来源，最近测试结果由 `GET /api/sources/tests` 返回。CLI/MCP 测试仍需可执行文件在服务端白名单中。

- `GET /api/search?q=...&sources=wikipedia,hackernews&limit=20&mode=local|ai`（包含运行 trace）
- `GET /api/runs?limit=20`、`GET /api/runs/{id}`（最近 30 次搜索的摘要与完整回溯）
- `GET /api/sources`、`POST /api/sources`、`PATCH /api/sources/{id}`、`PUT /api/sources/{id}`（仅自定义源）、`DELETE /api/sources/{id}`；`GET /api/sources/policy` 查询允许的程序路径；`GET /api/workflow/layout`、`PUT /api/workflow/layout` 保存节点位置（连线来自来源启用状态）
- `GET /api/model`、`PUT /api/model`、`GET /api/model/status`（只返回密钥是否就绪，不返回密钥）
- `GET /api/filter`、`PUT /api/filter`（`exclude_terms`、`exclude_domains`、`dedupe_titles`、`title_similarity`）

## 安全与限制

当前为本地单用户 MVP，没有账号或 API 身份认证；不要直接暴露到公网。生产部署需要增加认证和对自定义源、模型目标地址以及本地可执行程序的访问控制。外部接口可能限流或不可用，搜索结果中的警告会指出具体失败源。本地标题相似去重对至少三个词的标题或至少四字的中文标题生效，以降低短标题误删风险；跨 URL 的语义去重需要已配置的 Agent。
