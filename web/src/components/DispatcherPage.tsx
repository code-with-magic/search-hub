import { useState } from 'react'
import { Check, Clipboard, Command, Terminal } from 'lucide-react'

type Props = { sources: { enabled: boolean }[] }

const integrations = [
  {
    icon: Terminal,
    title: '命令行 CLI',
    description: '在终端直接调用同一套并发搜索引擎。',
    command: 'cargo run -- search "rust programming" --limit 10',
    footnote: '添加 --ai 可启用 Agent；--sources wikipedia,openlibrary 指定来源。',
  },
  {
    icon: Command,
    title: 'MCP 服务',
    description: '接入支持 MCP 的客户端，使用 search 和 list_sources 工具。',
    command: 'cargo run -- mcp',
    footnote: '使用 stdio 传输，search 工具可传入 mode: "local" 或 "ai"。',
  },
]

export default function DispatcherPage({ sources }: Props) {
  const [copied, setCopied] = useState<string | null>(null)

  async function copy(command: string) {
    await navigator.clipboard.writeText(command)
    setCopied(command)
    setTimeout(() => setCopied(null), 2000)
  }

  return (
    <main className="page-wrap integration-page">
      <div className="page-intro">
        <div className="eyebrow">INTEGRATIONS</div>
        <h1>在你习惯的地方搜索</h1>
        <p>不论来自网页、终端还是 MCP 客户端，背后使用的都是同一套并发搜索、过滤与去重能力。</p>
      </div>
      <div className="integration-grid">
        {integrations.map(({ icon: Icon, title, description, command, footnote }) => (
          <section className="integration-card" key={title}>
            <span className="integration-icon">
              <Icon size={21} />
            </span>
            <h2>{title}</h2>
            <p>{description}</p>
            <div className="command-line">
              <code>{command}</code>
              <button onClick={() => copy(command)} aria-label={`复制${title}命令`}>
                {copied === command ? <Check size={16} /> : <Clipboard size={16} />}
              </button>
            </div>
            <small>{footnote}</small>
          </section>
        ))}
      </div>
      <p className="integration-footnote">
        当前有 {sources.filter((source) => source.enabled).length} 个来源处于启用状态。CLI 与 MCP
        是调用入口，不会运行任意外部命令。
      </p>
    </main>
  )
}
