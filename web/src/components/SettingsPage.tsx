import { useEffect, useState, type FormEvent } from 'react'
import { BrainCircuit, Check, Filter, Info, KeyRound, ShieldCheck, Sparkles } from 'lucide-react'
import { Button } from './ui/button'
import { Input } from './ui/input'
import { Switch } from './ui/switch'
import type { FilterConfig, ModelConfig } from '../types'

type Props = {
  filter: FilterConfig
  model: ModelConfig
  modelReady: boolean
  onSaveFilter: (value: FilterConfig) => Promise<void>
  onSaveModel: (value: ModelConfig) => Promise<void>
}

const splitRules = (value: string) =>
  value
    .split(/[,，\n]/)
    .map((part) => part.trim())
    .filter(Boolean)

export default function SettingsPage({
  filter,
  model,
  modelReady,
  onSaveFilter,
  onSaveModel,
}: Props) {
  const [draftFilter, setDraftFilter] = useState(filter)
  const [termsText, setTermsText] = useState(filter.exclude_terms.join(', '))
  const [domainsText, setDomainsText] = useState(filter.exclude_domains.join(', '))
  const [draftModel, setDraftModel] = useState(model)
  const [filterStatus, setFilterStatus] = useState('')
  const [modelStatus, setModelStatus] = useState('')
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    setDraftFilter(filter)
    setTermsText(filter.exclude_terms.join(', '))
    setDomainsText(filter.exclude_domains.join(', '))
  }, [filter])
  useEffect(() => setDraftModel(model), [model])

  async function saveFilter(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setFilterStatus('')
    try {
      await onSaveFilter({
        ...draftFilter,
        exclude_terms: splitRules(termsText),
        exclude_domains: splitRules(domainsText),
      })
      setFilterStatus('已保存本地过滤规则')
    } catch (error) {
      setFilterStatus((error as Error).message)
    } finally {
      setBusy(false)
    }
  }

  async function saveModel(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setModelStatus('')
    try {
      await onSaveModel(draftModel)
      setModelStatus('已保存模型连接配置')
    } catch (error) {
      setModelStatus((error as Error).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="page-wrap settings-page">
      <div className="page-intro">
        <div className="eyebrow">PREFERENCES</div>
        <h1>让结果更贴近你</h1>
        <p>设置不想看到的内容；如果需要，再让 Agent 帮你识别语义重复。</p>
      </div>
      <div className="settings-grid">
        <form className="config-panel" onSubmit={saveFilter}>
          <div className="config-panel-title">
            <div className="config-title-icon amber">
              <Filter size={18} />
            </div>
            <div>
              <strong>本地筛选与去重</strong>
              <small>每次查询的确定性过滤规则</small>
            </div>
          </div>
          <div className="config-form">
            <label>
              排除关键词 <span>逗号或换行分隔</span>
              <textarea
                rows={3}
                value={termsText}
                onChange={(event) => setTermsText(event.target.value)}
                placeholder="广告, 招聘, sponsored"
              />
            </label>
            <label>
              排除域名 <span>包含子域名</span>
              <Input
                value={domainsText}
                onChange={(event) => setDomainsText(event.target.value)}
                placeholder="spam.example, ads.example"
              />
            </label>
            <div className="settings-switch-row">
              <div>
                <strong>标题相似度去重</strong>
                <small>Local 模式：英文 ≥3 词、中文 ≥4 字</small>
              </div>
              <Switch
                checked={draftFilter.dedupe_titles}
                onCheckedChange={(checked) =>
                  setDraftFilter({ ...draftFilter, dedupe_titles: checked })
                }
                aria-label="启用标题相似度去重"
              />
            </div>
            <label className="range-field">
              标题相似度阈值 <strong>{Math.round(draftFilter.title_similarity * 100)}%</strong>
              <input
                type="range"
                min="0.5"
                max="1"
                step="0.01"
                value={draftFilter.title_similarity}
                onChange={(event) =>
                  setDraftFilter({ ...draftFilter, title_similarity: Number(event.target.value) })
                }
                disabled={!draftFilter.dedupe_titles}
              />
            </label>
            <div className="settings-foot">
              <span>{filterStatus || '按规范化 URL 去重始终开启。'}</span>
              <Button disabled={busy} type="submit">
                <Check size={14} /> 保存本地规则
              </Button>
            </div>
          </div>
        </form>
        <form className="config-panel" onSubmit={saveModel}>
          <div className="config-panel-title">
            <div className="config-title-icon purple">
              <BrainCircuit size={18} />
            </div>
            <div>
              <strong>微型 Agent 模型</strong>
              <small>OpenAI 兼容 · 两步决策</small>
            </div>
          </div>
          <div className="config-form">
            <div className={`model-readiness ${modelReady ? 'is-ready' : ''}`}>
              <span className="readiness-dot" />{' '}
              {modelReady
                ? '模型密钥已就绪，可以启用 Agent'
                : `缺少服务端环境变量 ${model.api_key_env}`}
            </div>
            <div className="agent-steps">
              <span>
                <i>01</i> 规划筛选准则
              </span>
              <span>
                <i>02</i> 保留 / 合并判定
              </span>
              <span>
                <i>↳</i> 失败时本地回退
              </span>
            </div>
            <label>
              API Base URL
              <Input
                type="url"
                value={draftModel.base_url}
                onChange={(event) => setDraftModel({ ...draftModel, base_url: event.target.value })}
                placeholder="https://api.openai.com/v1/"
                required
              />
            </label>
            <label>
              模型名称
              <Input
                value={draftModel.model}
                onChange={(event) => setDraftModel({ ...draftModel, model: event.target.value })}
                placeholder="gpt-4o-mini"
                required
              />
            </label>
            <label>
              密钥环境变量名
              <Input
                value={draftModel.api_key_env}
                onChange={(event) =>
                  setDraftModel({ ...draftModel, api_key_env: event.target.value })
                }
                placeholder="OPENAI_API_KEY"
                required
              />
            </label>
            <div className="setting-note">
              <KeyRound size={15} />
              <span>
                仅可使用 OPENAI_API_KEY 或 SEARCH_HUB_MODEL_*
                专用变量；密钥需在服务端设置，不会进入数据库或浏览器。
              </span>
            </div>
            <div className="settings-foot">
              <span>{modelStatus || '未配置密钥时自动使用本地模式。'}</span>
              <Button disabled={busy} type="submit">
                <Check size={14} /> 保存模型配置
              </Button>
            </div>
          </div>
        </form>
      </div>
      <div className="settings-security">
        <ShieldCheck size={17} />
        <span>
          当前为本地单用户工作台；在公开网络提供服务之前，请先加入认证和来源地址访问控制。
        </span>
        <Info size={15} />
      </div>
    </div>
  )
}
