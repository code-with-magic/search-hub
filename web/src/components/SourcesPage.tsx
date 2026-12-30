import { useCallback, useEffect, useState, type DragEvent, type FormEvent } from 'react'
import {
  Background,
  Controls,
  Handle,
  Position,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
  useNodesState,
  useEdgesState,
  type Connection,
  type Edge,
  type Node,
  type NodeProps,
} from '@xyflow/react'
import '@xyflow/react/dist/style.css'
import { Code2, Globe2, Plus, ShieldCheck, Trash2, X } from 'lucide-react'
import { jsonRequest, request } from '../api'
import type { Source } from '../types'
import { Button } from './ui/button'
import { Input } from './ui/input'
import { Switch } from './ui/switch'
import '../styles/blueprint.css'

type SourceInput = Pick<
  Source,
  'name' | 'kind' | 'endpoint' | 'command' | 'args' | 'tool' | 'description' | 'max_results'
>
type Coordinates = { x: number; y: number }
type Layout = { positions: Record<string, Coordinates> }
type Props = {
  sources: Source[]
  onToggle: (source: Source) => Promise<void>
  onAdd: (input: SourceInput) => Promise<{ id: string }>
  onUpdate: (source: Source, input: SourceInput) => Promise<void>
  onRemove: (source: Source) => Promise<void>
}
type GraphData = {
  label: string
  detail: string
  kind: string
  enabled: boolean
  selected: boolean
}
const kinds = [
  { kind: 'http', label: 'HTTP', hint: 'JSON 接口', icon: Globe2 },
  { kind: 'cli', label: 'CLI', hint: '本地命令', icon: Code2 },
  { kind: 'mcp', label: 'MCP', hint: 'stdio 工具', icon: ShieldCheck },
] as const

function GraphNode({ data }: NodeProps<Node<GraphData>>) {
  const source = data.kind !== 'system'
  const Icon = kinds.find((item) => item.kind === data.kind)?.icon ?? Globe2
  return (
    <div
      className={`blueprint-node ${source ? '' : 'blueprint-system'} ${data.selected ? 'selected' : ''} ${data.enabled ? '' : 'muted'}`}
    >
      {source && <Handle type="target" position={Position.Left} isConnectable={false} />}
      {data.detail === '筛选 · 去重 · 排序' && (
        <Handle type="target" position={Position.Left} id="results" />
      )}
      <div className="blueprint-node-head">
        <Icon size={17} />
        <span>{data.kind.toUpperCase()}</span>
        {source && <span className={`blueprint-dot ${data.enabled ? 'on' : ''}`} />}
      </div>
      <strong>{data.label}</strong>
      <small title={data.detail}>{data.detail}</small>
      {data.detail !== '筛选 · 去重 · 排序' && (
        <Handle type="source" position={Position.Right} id="output" isConnectable={source} />
      )}
    </div>
  )
}
const providerCredentials: Record<string, string> = {
  keenable: '可无密钥使用公开接口；设置 KEENABLE_API_KEY 可使用正式接口。',
  exa: '在服务端设置 EXA_API_KEY。',
  tavily: '在服务端设置 TAVILY_API_KEY。',
  brave: '在服务端设置 BRAVE_API_KEY。',
}
const nodeTypes = { card: GraphNode }
const defaults: SourceInput = {
  name: '',
  kind: 'http',
  endpoint: '',
  command: '',
  args: [],
  tool: 'search',
  description: '',
  max_results: 15,
}

function Blueprint({ sources, onToggle, onAdd, onUpdate, onRemove }: Props) {
  const { screenToFlowPosition } = useReactFlow()
  const [graphNodes, setGraphNodes, onNodesChange] = useNodesState<Node<GraphData>>([])
  const [graphEdges, setGraphEdges, onEdgesChange] = useEdgesState<Edge>([])
  const [layout, setLayout] = useState<Layout>({ positions: {} })
  const [loaded, setLoaded] = useState(false)
  const [selected, setSelected] = useState<string | null>(null)
  const [draft, setDraft] = useState<SourceInput>(defaults)
  const [draftPosition, setDraftPosition] = useState<Coordinates | null>(null)
  const [allowed, setAllowed] = useState<string[]>([])
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)

  useEffect(() => {
    request<Layout>('/api/workflow/layout')
      .then(setLayout)
      .catch((e) => setError((e as Error).message))
      .finally(() => setLoaded(true))
    request<{ allowed: string[] }>('/api/sources/policy')
      .then((value) => setAllowed(value.allowed))
      .catch(() => setAllowed([]))
  }, [])
  const persist = useCallback(async (next: Layout) => {
    try {
      await request('/api/workflow/layout', jsonRequest('PUT', next))
    } catch (e) {
      setError((e as Error).message)
    }
  }, [])
  const active = sources.find((source) => source.id === selected)
  useEffect(() => {
    if (active)
      setDraft({
        name: active.name,
        kind: active.kind,
        endpoint: active.endpoint,
        command: active.command,
        args: active.args,
        tool: active.tool || 'search',
        description: active.description,
        max_results: active.max_results,
      })
  }, [selected])
  const graphSources = [...sources].sort(
    (a, b) =>
      Number(a.id.startsWith('custom-')) - Number(b.id.startsWith('custom-')) ||
      a.id.localeCompare(b.id),
  )
  const defaultPosition = (index: number): Coordinates => ({
    x: 355 + Math.floor(index / 70) * 320,
    y: 42 + (index % 70) * 128,
  })
  const nodes: Node<GraphData>[] = [
    {
      id: 'dispatch',
      type: 'card',
      position: { x: 30, y: 240 },
      draggable: false,
      deletable: false,
      data: {
        label: '查询分发',
        detail: '同一查询送往所有来源',
        kind: 'system',
        enabled: true,
        selected: false,
      },
    },
    ...graphSources.map((source, index) => ({
      id: source.id,
      type: 'card',
      deletable: false,
      position: layout.positions[source.id] ?? defaultPosition(index),
      data: {
        label: source.name,
        detail: source.endpoint || source.command || source.description,
        kind: source.kind,
        enabled: source.enabled,
        selected: source.id === selected,
      },
    })),
    {
      id: 'aggregate',
      type: 'card',
      position: { x: 750, y: 240 },
      draggable: false,
      deletable: false,
      data: {
        label: '并发聚合',
        detail: '筛选 · 去重 · 排序',
        kind: 'system',
        enabled: true,
        selected: false,
      },
    },
  ]
  const edges: Edge[] = sources.flatMap((source) => [
    {
      id: `dispatch-${source.id}`,
      source: 'dispatch',
      target: source.id,
      type: 'smoothstep',
      animated: false,
      style: { stroke: '#aabeb1', strokeDasharray: '5 5' },
      deletable: false,
    },
    ...(source.enabled
      ? [
          {
            id: `enabled-${source.id}`,
            source: source.id,
            sourceHandle: 'output',
            target: 'aggregate',
            targetHandle: 'results',
            type: 'smoothstep',
            animated: true,
            style: { stroke: '#4d9c74', strokeWidth: 2 },
          },
        ]
      : []),
  ])
  useEffect(() => {
    setGraphNodes(nodes)
  }, [sources, layout, selected])
  useEffect(() => {
    setGraphEdges(edges)
  }, [sources])
  function begin(kind: Source['kind'], position: Coordinates = defaultPosition(sources.length)) {
    setSelected(null)
    setDraft({ ...defaults, kind })
    setDraftPosition(position)
    setError('')
  }
  function drop(event: DragEvent) {
    event.preventDefault()
    const kind = event.dataTransfer.getData('application/search-hub-source')
    if (kind === 'http' || kind === 'cli' || kind === 'mcp')
      begin(kind, screenToFlowPosition({ x: event.clientX, y: event.clientY }))
  }
  async function save(event: FormEvent) {
    event.preventDefault()
    setSaving(true)
    setError('')
    try {
      const input = { ...draft, args: draft.args.map((arg) => arg.trim()).filter(Boolean) }
      if (active) await onUpdate(active, input)
      else {
        const { id } = await onAdd(input)
        if (draftPosition) {
          const next = { positions: { ...layout.positions, [id]: draftPosition } }
          setLayout(next)
          await persist(next)
        }
        setSelected(id)
        setDraftPosition(null)
      }
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setSaving(false)
    }
  }
  async function toggle(source: Source) {
    setError('')
    try {
      await onToggle(source)
    } catch (e) {
      setError((e as Error).message)
    }
  }
  async function remove() {
    if (!active) return
    setError('')
    try {
      await onRemove(active)
      const next = { positions: { ...layout.positions } }
      delete next.positions[active.id]
      setLayout(next)
      await persist(next)
      setSelected(null)
      setDraftPosition(null)
    } catch (e) {
      setError((e as Error).message)
    }
  }
  function connect(connection: Connection) {
    if (connection.target !== 'aggregate' || connection.source === 'dispatch') return
    const source = sources.find((item) => item.id === connection.source)
    if (source && !source.enabled) void toggle(source)
  }
  function disconnect(deleted: Edge[]) {
    deleted.forEach((edge) => {
      if (!edge.id.startsWith('enabled-')) return
      const source = sources.find((item) => item.id === edge.source)
      if (source?.enabled) void toggle(source)
    })
  }
  return (
    <main className="blueprint-page">
      <div className="blueprint-title">
        <div className="eyebrow">SOURCES / BLUEPRINT</div>
        <h1>搜索源蓝图</h1>
        <p>拖入来源并编辑参数；连接聚合节点即参与并发搜索，断开即停用。</p>
      </div>
      <div className="blueprint-workspace">
        <aside className="blueprint-palette">
          <div className="blueprint-panel-heading">
            节点库 <span>拖入画布</span>
          </div>
          {kinds.map(({ kind, label, hint, icon: Icon }) => (
            <button
              key={kind}
              className="palette-item"
              draggable
              onDragStart={(event) => {
                event.dataTransfer.setData('application/search-hub-source', kind)
                event.dataTransfer.effectAllowed = 'copy'
              }}
              onClick={() => begin(kind)}
            >
              <Icon size={19} />
              <span>
                <strong>{label}</strong>
                <small>{hint}</small>
              </span>
              <Plus size={16} />
            </button>
          ))}
          <div className="blueprint-palette-foot">
            <strong>并发执行</strong>
            <p>
              {sources.filter((source) => source.enabled).length} / {sources.length}{' '}
              个来源已连接。断开到聚合节点的连线可停用来源。
            </p>
          </div>
        </aside>
        <div
          className="blueprint-canvas"
          onDragOver={(event) => event.preventDefault()}
          onDrop={drop}
        >
          {loaded && (
            <ReactFlow
              nodes={graphNodes}
              edges={graphEdges}
              onNodesChange={onNodesChange}
              onEdgesChange={onEdgesChange}
              nodeTypes={nodeTypes}
              onNodeClick={(_, node) => {
                if (node.id !== 'dispatch' && node.id !== 'aggregate') {
                  setSelected(node.id)
                  setDraftPosition(null)
                  setError('')
                }
              }}
              onPaneClick={() => {
                setSelected(null)
                setDraftPosition(null)
              }}
              onNodeDragStop={(_, node, draggedNodes) => {
                const positions = { ...layout.positions }
                for (const moved of draggedNodes?.length ? draggedNodes : [node]) {
                  if (moved.id !== 'dispatch' && moved.id !== 'aggregate')
                    positions[moved.id] = moved.position
                }
                const next = { positions }
                setLayout(next)
                void persist(next)
              }}
              onConnect={connect}
              onEdgesDelete={disconnect}
              fitView
              fitViewOptions={{ padding: 0.15 }}
              nodesConnectable
              nodesDraggable
              deleteKeyCode={['Backspace', 'Delete']}
              minZoom={0.35}
              maxZoom={1.5}
              proOptions={{ hideAttribution: true }}
            >
              <Background color="#dce8dd" gap={20} />
              <Controls showInteractive={false} />
            </ReactFlow>
          )}
          <span className="blueprint-canvas-label">SOURCE GRAPH · 并发执行</span>
        </div>
        <aside className="blueprint-inspector">
          <div className="blueprint-panel-heading">
            节点属性{' '}
            <button
              aria-label="关闭属性面板"
              onClick={() => {
                setSelected(null)
                setDraftPosition(null)
              }}
            >
              <X size={16} />
            </button>
          </div>
          {active || draftPosition !== null ? (
            <>
              <div className="inspector-intro">
                <span className="eyebrow">{active ? 'SOURCE / EDIT' : 'SOURCE / CREATE'}</span>
                <h2>{active?.name || `新建 ${draft.kind.toUpperCase()} 来源`}</h2>
                <p>
                  {active?.id.startsWith('custom-') === false
                    ? '内置适配器连接固定；名称、说明和结果上限可编辑。'
                    : '配置直接写入搜索服务，保存后立即可用。'}
                </p>
              </div>
              {active && providerCredentials[active.id] && (
                <p className="inspector-credentials">
                  {providerCredentials[active.id]}密钥不会保存到节点配置中。
                </p>
              )}
              {active && (
                <label className="inspector-toggle">
                  <span>参与并发搜索</span>
                  <Switch checked={active.enabled} onCheckedChange={() => void toggle(active)} />
                </label>
              )}
              {
                <form className="config-form blueprint-form" onSubmit={save}>
                  {(!active || active.id.startsWith('custom-')) && (
                    <div className="connector-tabs" role="group" aria-label="来源类型">
                      {kinds.map(({ kind, label }) => (
                        <button
                          type="button"
                          key={kind}
                          className={draft.kind === kind ? 'active' : ''}
                          onClick={() => setDraft({ ...draft, kind })}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  )}
                  <label>
                    名称
                    <Input
                      required
                      maxLength={60}
                      placeholder="例如：团队知识库"
                      value={draft.name}
                      onChange={(event) => setDraft({ ...draft, name: event.target.value })}
                    />
                  </label>
                  {(!active || active.id.startsWith('custom-')) &&
                    (draft.kind === 'http' ? (
                      <label>
                        搜索接口 URL
                        <Input
                          required
                          type="url"
                          placeholder="https://search.example/search"
                          value={draft.endpoint}
                          onChange={(event) => setDraft({ ...draft, endpoint: event.target.value })}
                        />
                        <small>兼容 SearXNG JSON，自动附加 q 与 format=json。</small>
                      </label>
                    ) : (
                      <>
                        <label>
                          可执行文件绝对路径
                          <Input
                            required
                            placeholder="/opt/search-tools/search"
                            value={draft.command}
                            onChange={(event) =>
                              setDraft({ ...draft, command: event.target.value })
                            }
                          />
                        </label>
                        <label>
                          启动参数（每行一个）
                          <textarea
                            rows={3}
                            placeholder={
                              draft.kind === 'cli'
                                ? '--json\n{query}'
                                : '--config\n/path/to/config.json'
                            }
                            value={draft.args.join('\n')}
                            onChange={(event) =>
                              setDraft({ ...draft, args: event.target.value.split('\n') })
                            }
                          />
                        </label>
                        {draft.kind === 'mcp' && (
                          <label>
                            MCP 工具名
                            <Input
                              required
                              value={draft.tool}
                              onChange={(event) => setDraft({ ...draft, tool: event.target.value })}
                            />
                          </label>
                        )}
                        <p>
                          {allowed.length
                            ? `允许的程序：${allowed.join(', ')}`
                            : '服务端未配置程序白名单；CLI/MCP 暂不可保存。'}
                        </p>
                      </>
                    ))}
                  <label>
                    说明
                    <Input
                      maxLength={200}
                      placeholder="这个来源提供什么内容"
                      value={draft.description}
                      onChange={(event) => setDraft({ ...draft, description: event.target.value })}
                    />
                  </label>
                  <label>
                    单次最多返回{' '}
                    <Input
                      type="number"
                      min={1}
                      max={50}
                      required
                      value={draft.max_results}
                      onChange={(event) =>
                        setDraft({ ...draft, max_results: Number(event.target.value) })
                      }
                    />
                  </label>
                  <Button
                    disabled={
                      saving ||
                      ((!active || active.id.startsWith('custom-')) &&
                        draft.kind !== 'http' &&
                        !allowed.length)
                    }
                    type="submit"
                  >
                    {saving ? '保存中…' : active ? '保存修改' : '创建并连接'}
                  </Button>
                  {active?.id.startsWith('custom-') && (
                    <button
                      className="blueprint-remove"
                      type="button"
                      onClick={() => void remove()}
                    >
                      <Trash2 size={15} /> 删除来源
                    </button>
                  )}
                </form>
              }
            </>
          ) : (
            <div className="blueprint-placeholder">
              <Globe2 size={29} />
              <strong>选择一个来源节点</strong>
              <p>点击节点查看配置，或从左侧拖入新来源。</p>
            </div>
          )}
          {error && (
            <p className="form-error blueprint-error" role="alert">
              {error}
            </p>
          )}
        </aside>
      </div>
    </main>
  )
}
export default function SourcesPage(props: Props) {
  return (
    <ReactFlowProvider>
      <Blueprint {...props} />
    </ReactFlowProvider>
  )
}
