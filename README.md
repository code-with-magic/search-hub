# Search Hub

## 这是什么

Search Hub 是可自行部署的多源搜索工具。它把 Wikipedia、Open Library、Hacker News 以及可选的 Keenable、Exa、Tavily、Brave 等来源汇集到一个搜索界面，也提供本地 CLI 和 MCP 入口。搜索源和筛选规则可以在网页中配置；来源蓝图只用于配置，不占用搜索首页。

## 优点

- 多来源并发搜索：先返回的结果可以先读，慢来源不会挡住快来源。
- 本地相关性排序、规则筛选和 URL/标题去重；可选模型 Agent 语义筛选，失败时回退到本地模式。
- HTTP、受白名单限制的 CLI/MCP 搜索源可配置；来源可先测试再启用，运行日志可回溯每段耗时。
- 同一套本地 SQLite 配置供 Web、CLI、MCP 使用；CLI 在本地并发请求来源、聚合和筛选，**不需要连接已运行的 Web 服务**。

## 使用方式

### Docker 部署

本机安装 Docker Engine 和 Compose 插件后，在项目目录运行：

```bash
docker compose up --build -d
# 或使用已发布的镜像：
docker run -d --name search-hub -p 127.0.0.1:8080:8080 \
  -v search-hub-data:/app/data ghcr.io/code-with-magic/search-hub:latest
```

打开 `http://127.0.0.1:8080`，到「搜索源」测试并启用需要的来源。SQLite 配置和运行历史保存在 `/app/data`；不要丢弃数据卷。默认只监听宿主机本地地址，应用**没有登录认证**，不要直接暴露到公网。

可选来源需要在容器环境中提供 `EXA_API_KEY`、`TAVILY_API_KEY`、`BRAVE_API_KEY`；Keenable 无密钥可使用公开接口，`KEENABLE_API_KEY` 用于正式接口。Agent 的模型密钥使用 `OPENAI_API_KEY` 或 `SEARCH_HUB_MODEL_*`，不与搜索密钥混用。用 Compose 时可在未提交到 Git 的 `.env` 中设置密钥；直接 `docker run` 时用 `--env-file` 传入。第三方请求可能产生费用。

### CLI 搜索

CLI 直接读取本地 SQLite 配置，自己并发请求已启用来源并在本地排序、筛选、去重，**不通过 Web API**。从源码运行（需要 Rust 1.85+）：

```bash
cargo run --release -- search "rust programming" --limit 10
cargo run --release -- search "rust programming" --sources wikipedia,openlibrary
cargo run --release -- search "rust programming" --ai --quiet
cargo run --release -- sources
```

CLI 搜索结果始终以 JSON 输出到 stdout；默认在 stderr 打印逐来源等待、完成与汇总筛选进度，`--quiet` 只关闭进度，不隐藏 JSON。未启用的来源不会被搜索。默认数据库为 `data/search-hub.sqlite`，可通过 `SEARCH_HUB_DB=/path/to/search-hub.sqlite` 指定。

在已有 Docker 容器中调用同一份配置和数据：

```bash
docker exec search-hub search-hub search "rust programming" --quiet
# 使用 Compose 启动时：
docker compose exec -T search-hub search-hub search "rust programming" --quiet
```

如果只安装二进制，使用 `search-hub search "rust programming"`；仍需给它可写的数据库路径并配置所需密钥。
